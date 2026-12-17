---
id: TASKS-L05
spec: SPEC-L05
status: Draft
---
# Tasks — SPEC-L05 (Lens blur theo độ sâu)

Routing SDD §7.2: toán CoC/bokeh/WGSL = Sonnet high (Opus nếu fail 2 lần); spike = Opus high; IPC/sidecar/UI = Sonnet medium; fixture tổng hợp, i18n = Haiku; duyệt golden, license = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU là tham chiếu (Constitution 4.2); không asset/model ngoài manifest; không log toạ độ/đường dẫn; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** spec Approved (Constitution 13.1), M05 (`subject`), M01 (gradient, brush), CHG P02/P13 (đề xuất), PO chốt Q-17 (đề xuất).

```mermaid
flowchart LR
  01-->03
  02-->04
  03-->04
  04-->05
  04-->06
  05-->07
  06-->07
  03-->08
```

## T-L05-01 — Kiểu tham số, schema `lens_blur.*`, node N15B (contracts → code)
- **Refs:** REQ-L05-01, REQ-L05-11, contracts/lensblur_types.rs, contracts/schema-extension.md
- **Depends:** —
- **Files:** `crates/literaw-core/src/params/lens_blur.rs`, `crates/literaw-core/src/nodes/registry.rs`, `crates/literaw-core/tests/lens_blur_params.rs`, `tools/gen-contracts/`
- **Mô tả:** `LensBlurParams` (serde + schemars + bytemuck uniforms), path → N15B, node pass-through khi `amount` = 0; schema + TS sinh.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LBL-001 (round-trip; amount 0 bit-identical; path dirty đúng N15B)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-02 — Spike: phân lớp K, mip vs separable vs gather, viền tóc
- **Refs:** REQ-L05-07, REQ-L05-14, plan §6, Q6
- **Depends:** —
- **Files:** `spikes/l05-lensblur/` (nhánh `spike/l05-lensblur`, không merge), `specs/features/SPEC-L05-lens-blur-depth/verification.md` (chỉ mục báo cáo spike)
- **Mô tả:** So sánh chất lượng (vs scatter tham chiếu) và thời gian Tier B/C trên SYN-DOF; đề xuất K, r_max, ngưỡng mip. Time-box 2 ngày.
- **Routing:** model=opus · effort=high · agent=spec-writer (Sonnet hiện thực mã spike)
- **Test trước:** — (spike; đầu ra là báo cáo + đề xuất hằng số)
- **DoD:**
  - [ ] Báo cáo trong verification.md §3
  - [ ] Hằng số được Imaging Lead duyệt
- **Trạng thái:** Todo

## T-L05-03 — DepthProvider `layers` + brush sửa độ sâu + hạ cấp `ai_depth`
- **Refs:** REQ-L05-02, REQ-L05-03, REQ-L05-05, REQ-L05-06, REQ-L05-16, REQ-L05-17, depth-sources.md §1–2, §4
- **Depends:** T-L05-01
- **Files:** `crates/literaw-pipeline/src/depth/{layers,edit,provider}.rs`, `crates/literaw-pipeline/tests/depth_layers.rs`, `crates/literaw-golden/fixtures/syn_dof/`
- **Mô tả:** D từ `subject`/`person` + gradient M01 + nét `lrs1`; `D_f`; hạ cấp khi model vắng; không chủ thể → gợi ý `point`/vô hiệu; fixture SYN-DOF thủ tục.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LBL-002 (D, D_f, GeomMap), TC-INT-LBL-002 (hạ cấp), TC-INT-LBL-005 (không chủ thể)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-04 — CPU tham chiếu: CoC, phân lớp, tích chập chuẩn hóa, pull-push, kernel, highlight
- **Refs:** REQ-L05-06, REQ-L05-07, REQ-L05-08, REQ-L05-09, REQ-L05-10, lensblur-math.md §1–5
- **Depends:** T-L05-02, T-L05-03
- **Files:** `crates/literaw-pipeline/src/lens_blur/reference.rs`, `crates/literaw-pipeline/tests/lens_blur_ref.rs`
- **Mô tả:** Hiện thực f32 tham chiếu + scatter chính xác (chỉ test) để làm golden.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LBL-003 (CoC), TC-UNIT-LBL-004 (không lan màu, trọng số ≥ 1e-3 sau pull-push), TC-UNIT-LBL-005 (kernel năng lượng/hình, không clip)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-05 — GPU WGSL N15B + preview CoC tỉ lệ + tile
- **Refs:** REQ-L05-12, REQ-L05-13, REQ-L05-14, REQ-L05-15
- **Depends:** T-L05-04
- **Files:** `crates/literaw-gpu/src/kernels/lens_blur/`, `crates/literaw-core/src/nodes/lens_blur.rs`, `crates/literaw-golden/tests/lens_blur.rs`, `benches/lens_blur.rs`
- **Mô tả:** 4 pass (coc, layer_conv, pullpush, composite); mip cho r lớn; halo tile; pass-through khi độ sâu chưa sẵn; export chờ job độ sâu.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-LBL-001, TC-GOLD-LBL-002, TC-GOLD-LBL-003, TC-GOLD-LBL-004, TC-INT-LBL-003, TC-INT-LBL-004, TC-PERF-LBL-001
- **DoD:**
  - [ ] Code + test xanh; golden được Imaging Lead duyệt
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-06 — IPC, cache/dirty, riêng tư
- **Refs:** REQ-L05-01, REQ-L05-11, REQ-L05-20
- **Depends:** T-L05-04
- **Files:** `src-tauri/src/commands/develop.rs`, `src-tauri/src/commands/lens_blur.rs`, `src-tauri/tests/lens_blur_ipc.rs`
- **Mô tả:** Path `/lens_blur/*`, `lens_blur_depth_preview` (đề xuất), sự kiện tiến trình; kiểm không ghi bản đồ độ sâu, không mạng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LBL-001 (dirty chỉ N15B…, sidecar không có D, 0 byte mạng)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-07 — UI nhóm Xóa phông, điểm nét, brush, overlay độ sâu, i18n
- **Refs:** REQ-L05-16, REQ-L05-17, REQ-L05-19, spec §6
- **Depends:** T-L05-05, T-L05-06
- **Files:** `ui/src/lib/panels/effects/LensBlurGroup.svelte`, `ui/src/lib/viewer/overlays/DepthOverlay.svelte`, `locales/vi.json`, `locales/en.json`, `ui/e2e/lens-blur.spec.ts`
- **Mô tả:** Control theo §6.1; chọn điểm nét chuột + bàn phím; brush giữ nét/làm mờ; overlay có chú giải; mục AI chỉ hiện khi có model qua gate.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-LBL-001, TC-E2E-LBL-002, TC-E2E-LBL-003
- **DoD:**
  - [ ] Code + test xanh (`pnpm test`, `pnpm e2e`)
  - [ ] i18n vi+en, tooltip key, `pnpm i18n:check`
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-L05-08 — Bias viền theo Monk + đánh giá `layers` vs `ai_depth` (dev_only)
- **Refs:** REQ-L05-18, REQ-L05-04, AC-L05-11
- **Depends:** T-L05-03
- **Files:** `crates/literaw-golden/tests/lens_blur_bias.rs`, `specs/features/SPEC-L05-lens-blur-depth/verification.md`
- **Mô tả:** Bộ chân dung có release phân nhóm Monk; CI95 bootstrap; báo cáo so sánh chất lượng với model độ sâu chạy `dev_only` (không phân phối) cho PO/Legal.
- **Routing:** model=human · effort=high · agent=test-writer (QA + Legal duyệt)
- **Test trước:** TC-GOLD-LBL-005
- **DoD:**
  - [ ] Báo cáo bias + so sánh trong verification.md
  - [ ] Không model `dev_only` nào lọt vào profile release (speclint `models`)
- **Trạng thái:** Todo
