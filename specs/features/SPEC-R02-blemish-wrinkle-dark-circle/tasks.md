---
id: TASKS-R02
spec: SPEC-R02
status: Draft
---
# Tasks — SPEC-R02 (Khuyết điểm, nếp nhăn, quầng thâm)

Routing SDD §7.2: toán ảnh/LoG/Frangi/WGSL = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; fixture/test từ AC, i18n = Haiku; gán nhãn, BAP, duyệt golden = human. **DoD chung:** như SPEC-R01 tasks (test trước, fmt/clippy, không `unwrap()`, CPU tham chiếu, không log toạ độ, không ảnh chưa release, cập nhật RTM/verification). **Chặn bởi:** R01 T-R01-02 (dải B0/B1/B2, `skin-common`), M04 (mask), M06 (engine heal — đề xuất; dùng mock), M02 (gate phân loại/LaMa).

```mermaid
flowchart LR
  01-->02-->03-->04-->06-->07-->08
  02-->05
  01-->09
  01-->10
  07-->11
  09-->12
  10-->12
  08-->12-->13
  03-->14
```

## T-R02-01 — Kiểu lớp, schema, mặc định level/ngữ cảnh
- **Refs:** REQ-R02-07, REQ-R02-12, REQ-R02-15, REQ-R02-22, contracts/blemish_types.rs, contracts/blemish.schema.json
- **Depends:** T-R01-01
- **Files:** `crates/literaw-retouch/src/blemish/{params,defaults}.rs`, `crates/literaw-retouch/tests/blemish_params.rs`, `tools/gen-contracts/`
- **Mô tả:** Kiểu `BlemishLayerParams`, `WrinkleParams`, `DarkCircleParams`, `BlemishProposal`; id blake3 ổn định; bảng mặc định §6.1 (level + ngữ cảnh).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-005 (serde round-trip; schema sinh = contract; id ổn định với nhiễu toạ độ < 5e-5; `wrinkle_factor` kẹp 0,9)
- **DoD:**
  - [ ] Code + test xanh; gen-contracts sạch
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-02 — Bộ dò heuristic (CPU): miền Ω, LoG đa thang L/a*, lọc, gộp + spike nhãn sớm
- **Refs:** REQ-R02-01, REQ-R02-02, REQ-R02-03, AC-R02-01, contracts/blemish-rules.md §1–2, Q1
- **Depends:** T-R02-01, T-R01-02
- **Files:** `crates/literaw-retouch/src/blemish/detect.rs`, `crates/literaw-retouch/tests/blemish_detect.rs`, `crates/literaw-golden/fixtures/syn_blem/`
- **Mô tả:** Sinh SYN-BLEM; dò tất định; spike đo recall/precision trên 30 ảnh nhãn sớm (báo cáo).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-001 (SYN-BLEM recall 100 % với c ≥ 2,6; 0 điểm trong protect/tóc/dưới mắt; 2 lần chạy cùng danh sách)
- **DoD:**
  - [ ] Code + test xanh; ≤ 1,2 s CPU mỗi mặt
  - [ ] Báo cáo spike trong verification.md
- **Trạng thái:** Todo

## T-R02-03 — Kind + freckle field
- **Refs:** REQ-R02-04, REQ-R02-05, AC-R02-02, contracts/blemish-rules.md §3–4
- **Depends:** T-R02-02
- **Files:** `crates/literaw-retouch/src/blemish/{kinds,freckle}.rs`, `crates/literaw-retouch/tests/blemish_kinds.rs`
- **Mô tả:** Đo Δ CIELAB đĩa/vành, quy tắc ưu tiên, độ tròn, gradient biên; cụm mật độ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-003 (kind đúng ≥ 95 % SYN; bất biến phơi sáng ×0,5/×2; cụm 30 chấm → freckle_field keep)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-04 — Chọn nguồn patch + khớp năng lượng P + cổng heal (mock M06)
- **Refs:** REQ-R02-09, REQ-R02-10, REQ-R02-11, AC-R02-05, Q2
- **Depends:** T-R02-03
- **Files:** `crates/literaw-retouch/src/blemish/{source,apply}.rs`, `crates/literaw-retouch/tests/blemish_heal.rs`
- **Mô tả:** `choose_source` tất định; `SkinHealPort` với adapter tới SPEC-M06 (đề xuất) và mock; khớp năng lượng P.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-004 (nguồn trong da cùng mặt, ngoài protect, không chồng ứng viên; tie theo góc; E(P) ∈ [0,7; 1,3])
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-05 — Kernel WGSL LoG/Frangi + parity
- **Refs:** REQ-R02-02, REQ-R02-13, REQ-R02-21, AC-R02-01
- **Depends:** T-R02-02
- **Files:** `crates/literaw-gpu/src/kernels/blemish/{log_pyramid,frangi}.wgsl`, `crates/literaw-gpu/src/kernels/blemish/mod.rs`, `crates/literaw-gpu/tests/blemish_parity.rs`
- **Mô tả:** Tháp LoG chuẩn hóa thang, cực trị 3×3×3 (đọc về CPU danh sách), Frangi đa thang.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-002 (danh sách GPU = CPU; đáp ứng |Δ| ≤ 1e-4)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] Benchmark dò ≤ 400 ms Tier B
- **Trạng thái:** Todo

## T-R02-06 — Lớp `blemish` trong N15 (amount, feather, bật/tắt điểm, cache patch)
- **Refs:** REQ-R02-08, REQ-R02-12, REQ-R02-18, AC-R02-04, AC-R02-05
- **Depends:** T-R02-04, T-R01-09
- **Files:** `crates/literaw-core/src/nodes/retouch/blemish.rs`, `crates/literaw-core/tests/retouch_blemish_node.rs`
- **Mô tả:** Áp đĩa 1,6r với feather 0,4r; render lại vùng; tắt điểm → pixel gốc; cache theo (id, khóa, engine).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-BLM-001 (biên ΔE00 ≤ 1,5; |ΔL| biên ≤ 0,02; TRS ≥ 0,95), TC-INT-BLM-002 (tắt điểm ΔE00 max ≤ 0,1)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-07 — IPC detect/apply + ret_apply_auto (phần R02) + SkinMetrics
- **Refs:** REQ-R02-01, REQ-R02-09, REQ-R02-15, REQ-R02-19, REQ-R02-20, REQ-R02-23, AC-R02-06, AC-R02-11, AC-R02-13
- **Depends:** T-R02-06
- **Files:** `crates/literaw-app/src/commands/retouch_blemish.rs`, `crates/literaw-app/tests/retouch_blemish_ipc.rs`, `ui/src/lib/ipc/bindings.ts` (sinh)
- **Mô tả:** Job nền có hủy (`job://*`), `skipped[]`, mặc định level/ngữ cảnh, metrics R02.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BLM-003, TC-INT-BLM-004, TC-INT-BLM-005
- **DoD:**
  - [ ] Code + test xanh; bindings khớp
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R02-08 — UI duyệt đề xuất (overlay, danh sách, phím) + i18n + tooltip
- **Refs:** REQ-R02-08, REQ-R02-24, AC-R02-04, AC-R02-14
- **Depends:** T-R02-07
- **Files:** `ui/src/lib/panels/retouch/BlemishReview.svelte`, `ui/src/lib/panels/retouch/BlemishReview.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Overlay hình theo trạng thái/kind, Tab/Space, thêm điểm tay, giữ nốt ruồi/tàn nhang, Amount.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui; i18n: model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-E2E-BLM-001, TC-E2E-BLM-002
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [ ] i18n vi+en, tooltip key
- **Trạng thái:** Todo

## T-R02-09 — Lớp `wrinkle` (Frangi, vùng landmark, keep)
- **Refs:** REQ-R02-13, AC-R02-07, contracts/blemish-rules.md §6
- **Depends:** T-R02-01, T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/wrinkle.rs`, `crates/literaw-retouch/tests/skin_wrinkle.rs`, `crates/literaw-golden/fixtures/syn_wrinkle/`
- **Mô tả:** Bản đồ W, trọng số vùng, R_w chuẩn hóa loại trừ rãnh, ΔL chỉ trên B0.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-040 (độ sâu giảm theo keep; P ≤ 2 %; đốm tròn ≥ 90 %; rãnh mũi–má ≤ 50 % mức trán)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-10 — Lớp `dark_circle` (tham chiếu má, kẹp, chroma)
- **Refs:** REQ-R02-14, AC-R02-08, contracts/blemish-rules.md §7
- **Depends:** T-R02-01, T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/dark_circle.rs`, `crates/literaw-retouch/tests/skin_dark_circle.rs`
- **Mô tả:** Tham chiếu cùng bên/bên kia/`no_reference`; ΔL kẹp; hồi a,b dải thấp.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-041 (L sau ≤ L_ref + 0,01; ΔL ≤ 0,10; C* ≥ 0,8·C* má; P ≤ 3 %)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R02-11 — Bộ phân loại tùy chọn (cổng, gate, fallback) — không gồm huấn luyện
- **Refs:** REQ-R02-06, REQ-R02-25, AC-R02-03, AC-R02-15, IMP-AI-010
- **Depends:** T-R02-07
- **Files:** `crates/literaw-ai/src/blemish_cls.rs`, `crates/literaw-ai/tests/blemish_cls.rs`
- **Mô tả:** Patch 32×32 chuẩn hóa theo r, ORT int8 qua ModelRegistry/LicenseGate, score kết hợp, fallback heuristic; mock model cho test.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BLM-001 (có/vắng model), TC-INT-BLM-006 (0 byte mạng; manifest dữ liệu có cờ huấn luyện)
- **DoD:**
  - [ ] Code + test xanh; license gate CI xanh
- **Trạng thái:** Todo

## T-R02-12 — Golden + perf
- **Refs:** AC-R02-05, AC-R02-06, AC-R02-07, AC-R02-08, AC-R02-12
- **Depends:** T-R02-08, T-R02-09, T-R02-10
- **Files:** `crates/literaw-golden/tests/blemish.rs`, `crates/literaw-golden/golden/blemish/` (PR riêng, người duyệt), `crates/literaw-retouch/benches/blemish.rs`
- **Mô tả:** Golden G3 heal/wrinkle/dark_circle theo level; bench §5.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: Imaging duyệt golden
- **Test trước:** TC-GOLD-BLM-002, TC-GOLD-SKIN-040, TC-GOLD-SKIN-041, TC-PERF-BLM-001, TC-PERF-BLM-002
- **DoD:**
  - [ ] Golden được người duyệt
  - [ ] Benchmark trong budget
- **Trạng thái:** Todo

## T-R02-13 — Đánh giá precision/recall + bias Monk + BAP
- **Refs:** REQ-R02-16, REQ-R02-17, AC-R02-09, AC-R02-10, Q3
- **Depends:** T-R02-12
- **Files:** `tools/beauty-eval/src/blemish_eval.rs`, `reports/bias-r02-<date>.md`, `specs/features/SPEC-R02-blemish-wrinkle-dark-circle/verification.md`
- **Mô tả:** Khớp theo blemish-rules §5, CI95 theo nhóm Monk; BAP cùng đợt R01.
- **Routing:** model=sonnet · effort=low · agent=test-writer; human: QA gán nhãn + chạy BAP
- **Test trước:** TC-GOLD-BLM-003, TC-GOLD-BLM-004
- **DoD:**
  - [ ] Báo cáo đính kèm verification.md; nhóm thiếu dữ liệu ghi rõ
- **Trạng thái:** Todo

## T-R02-14 — Bàn giao dữ liệu nhãn cho IMP-AI-010 (quy trình, không code sản phẩm)
- **Refs:** REQ-R02-25, IMP-AI-010, Q3
- **Depends:** T-R02-03
- **Files:** `docs/08-qa/07_TEST_DATA_MANAGEMENT.md` (mục blemish — PR riêng, QA duyệt), `tools/beauty-eval/labeling/blemish_guide.md`
- **Mô tả:** Hướng dẫn gán nhãn, schema nhãn, quy tắc release huấn luyện, chia 60/40 giữ kín.
- **Routing:** model=haiku · effort=low · agent=test-writer; human: QA + Legal duyệt
- **Test trước:** TC-INT-BLM-006 (kiểm cờ release trong manifest dữ liệu)
- **DoD:**
  - [ ] QA + Legal duyệt
- **Trạng thái:** Todo
