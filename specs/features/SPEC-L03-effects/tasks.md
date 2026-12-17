---
id: TASKS-L03
spec: SPEC-L03
status: Draft
---
# Tasks — SPEC-L03 (Hiệu ứng N16)

Routing SDD §7.2: toán hiệu ứng + WGSL = Sonnet high (Opus khi fail 2 lần); thư viện texture/IPC = Sonnet medium; test từ AC/i18n = Haiku; duyệt golden thẩm mỹ = human. **DoD chung:** test "Test trước" viết trước và xanh; fmt, clippy -D warnings, `pnpm check`; không `unwrap()`; WGSL qua naga validate; không chuỗi hardcode; cập nhật `tasks.md`, RTM, `verification.md`; golden không regenerate để ép xanh. **Chặn bởi:** T-P10-08 (`GeomMap`), T-P11-12 (`GlobalPasses`), T-P06-02 (`curvespace`), T-P02-05 (`ParamStore`).

```mermaid
flowchart LR
  01-->02-->03
  02-->04
  02-->05
  03-->06
  04-->06
  05-->06
  01-->09
  09-->10
  06-->07
  10-->07
  07-->08
  09-->11
  11-->12
  08-->12
```

## T-L03-01 — CHG đề xuất P02 (schema `effects.*`, dirty N16 theo geometry) + kiểu Rust
- **Refs:** REQ-L03-21, REQ-L03-03, contracts/schema-extension.md, contracts/effects_types.rs
- **Depends:** T-P02-02
- **Files:** `specs/changes/` (tệp CHG đề xuất mới — chỉ tạo), `crates/literaw-core/src/params/effects.rs`, `crates/literaw-core/tests/effects_schema.rs`
- **Mô tả:** Soạn CHG; sau khi duyệt, thêm trường mới với mặc định neutral, `x-literaw`, migration P13; test kích thước uniform.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-011
- **DoD:**
  - [ ] CHG mở; code chỉ merge khi CHG duyệt
  - [ ] gen-contracts sạch; fmt, clippy
- **Trạng thái:** Todo

## T-L03-02 — CPU tham chiếu + test bất biến (viết test trước)
- **Refs:** REQ-L03-01, REQ-L03-02, REQ-L03-04…REQ-L03-13, REQ-L03-15, contracts/effects-math.md
- **Depends:** T-L03-01, T-P06-02
- **Files:** `crates/literaw-pipeline/src/nodes/n16_effects/cpu_ref.rs`, `crates/literaw-pipeline/tests/n16_invariants.rs`
- **Mô tả:** Hiện thực đúng công thức §1–§9 bằng f32 thuần (rayon), làm chuẩn so GPU; test bất biến §10.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-001, TC-UNIT-FX-002, TC-UNIT-FX-004, TC-UNIT-FX-006, TC-UNIT-FX-007, TC-UNIT-FX-008
- **DoD:**
  - [ ] Test xanh; fmt, clippy
- **Trạng thái:** Todo

## T-L03-03 — `ViewCoordMap` + dirty N16 theo geometry
- **Refs:** REQ-L03-03, AC-L03-02
- **Depends:** T-L03-02, T-P10-08
- **Files:** `crates/literaw-pipeline/src/nodes/n16_effects/coords.rs`, tests
- **Mô tả:** Lưới 129² qua `GeomMap`, key cache, upload RG32F; kiểm sai số ≤ 0,5 px.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-003
- **DoD:**
  - [ ] Test xanh; dựng lại ≤ 20 ms
- **Trạng thái:** Todo

## T-L03-04 — WGSL grain (pcg3d, value noise, κ) bit-khớp CPU
- **Refs:** REQ-L03-04…REQ-L03-08, REQ-L03-22, AC-L03-03, AC-L03-04
- **Depends:** T-L03-02
- **Files:** `crates/literaw-gpu/shaders/n16_effects.wgsl`, `crates/literaw-pipeline/src/nodes/n16_effects/grain.rs`, tests
- **Mô tả:** Hàm băm u32 wrapping, Irwin–Hall, quintic, octave theo footprint; seed từ fast_hash.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-005, TC-GOLD-FX-002
- **DoD:**
  - [ ] GPU vs CPU ≤ 1 LSB 16-bit trên 3 adapter; ≤ 2 ms fit-screen
- **Trạng thái:** Todo

## T-L03-05 — WGSL vignette (exposure/paint, highlights, roundness)
- **Refs:** REQ-L03-09, REQ-L03-10, AC-L03-02
- **Depends:** T-L03-02
- **Files:** `crates/literaw-gpu/shaders/n16_effects.wgsl`, `crates/literaw-pipeline/src/nodes/n16_effects/vignette.rs`, tests
- **Mô tả:** Siêu-ellipse trong V, smootherstep, hai kiểu.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-FX-001
- **DoD:**
  - [ ] Golden xanh (duyệt Imaging); ≤ 1 ms
- **Trạng thái:** Todo

## T-L03-06 — Node N16 điều phối + kernel hợp nhất + bỏ qua + đăng ký pipeline
- **Refs:** REQ-L03-01, REQ-L03-02, REQ-L03-19, AC-L03-01, AC-L03-10
- **Depends:** T-L03-03, T-L03-04, T-L03-05
- **Files:** `crates/literaw-pipeline/src/nodes/n16_effects/mod.rs`, `crates/literaw-pipeline/tests/n16_tile.rs`
- **Mô tả:** `enable_mask`, pass-through, cache key (params + `ViewCoordMap.key` + texture hash), tile + halo 0 cho phần per-pixel.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-FX-002
- **DoD:**
  - [ ] Tile vs full ≤ 0,1 (grain/vignette/leak); amount 0 bit-identical
- **Trạng thái:** Todo

## T-L03-07 — Glow/halation/rays: pass toàn cục 1/8 (pyramid, Gaussian cắt 3σ, tích lũy xuyên tâm)
- **Refs:** REQ-L03-11, REQ-L03-12, REQ-L03-13, REQ-L03-24, AC-L03-05, AC-L03-06, AC-L03-07
- **Depends:** T-L03-06, T-L03-10, T-P11-12
- **Files:** `crates/literaw-pipeline/src/global_passes/effects.rs`, `crates/literaw-gpu/shaders/{n16_pyramid,n16_halation,n16_rays}.wgsl`, tests
- **Mô tả:** Bright-pass trên x0, đăng ký `GlobalPasses`, upsample bilinear trong kernel; cờ `fx-light`, `fx-rays-leak`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-FX-003, TC-GOLD-FX-004, TC-GOLD-FX-005
- **DoD:**
  - [ ] Golden duyệt; glow ≤ 12 ms L0 24MP; halation hỗ trợ hữu hạn
- **Trạng thái:** Todo

## T-L03-08 — Golden đầy đủ GPU vs CPU, tile vs full, preview vs export + perf
- **Refs:** REQ-L03-19, REQ-L03-20, AC-L03-10, AC-L03-11
- **Depends:** T-L03-07
- **Files:** `crates/literaw-golden/tests/effects.rs`, `testdata/golden/effects/manifest.json`, `crates/literaw-pipeline/benches/n16.rs`, `e2e/perf/effects_slider.spec.ts`
- **Mô tả:** G1–G8 × 12 cấu hình; 3 adapter; đo thời gian từng hiệu ứng, VRAM.
- **Routing:** model=haiku · effort=medium · agent=test-writer (người duyệt: Imaging)
- **Test trước:** TC-GOLD-FX-007, TC-PERF-FX-001, TC-PERF-FX-002
- **DoD:**
  - [ ] Trong ngân sách; golden duyệt PR riêng
- **Trạng thái:** Todo

## T-L03-09 — Thư viện texture leak: 12 generator thủ tục + cache
- **Refs:** REQ-L03-16, contracts/leak-generators.md, AC-L03-08
- **Depends:** T-L03-01
- **Files:** `crates/literaw-io/src/fx_texture/{mod,builtin}.rs`, tests
- **Mô tả:** Hàm sinh tất định, chuyển sRGB → linear Rec.2020, cache đĩa theo `impl_version`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-009
- **DoD:**
  - [ ] Hash ổn định; ≤ 80 ms/texture
- **Trạng thái:** Todo

## T-L03-10 — Leak: texture người dùng (giới hạn, giải mã an toàn), IPC `fx_texture_*`, áp screen/add, thiếu texture
- **Refs:** REQ-L03-15, REQ-L03-17, REQ-L03-18, AC-L03-08, AC-L03-09
- **Depends:** T-L03-09, T-L03-06
- **Files:** `crates/literaw-io/src/fx_texture/user.rs`, `crates/literaw-app/src/fx/commands.rs`, `crates/literaw-pipeline/src/nodes/n16_effects/leak.rs`, tests
- **Mô tả:** `image::Limits`, id blake3, Thùng rác khi xóa, `dev://degraded{leak_missing}`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-010, TC-INT-FX-001, TC-GOLD-FX-006
- **DoD:**
  - [ ] Test xanh; RSS ≤ 256 MB với tệp độc
- **Trạng thái:** Todo

## T-L03-11 — UI panel Hiệu ứng + tay nắm điểm nguồn + i18n vi/en + guide
- **Refs:** REQ-L03-14, REQ-L03-23, AC-L03-07, AC-L03-13, spec §6
- **Depends:** T-L03-09, T-F05-12
- **Files:** `ui/src/lib/panels/effects/*.svelte`, `ui/src/lib/canvas/RaysSourceHandle.svelte`, `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/08-hieu-ung-anh-sang-film.md`, `docs/05-ux/user-guide/en/08-hieu-ung-anh-sang-film.md`, `e2e/effects/*.spec.ts`
- **Mô tả:** Tier 1/2/3, nút bật/tắt nhanh, gợi ý zoom grain, bàn phím cho tay nắm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-FX-001, TC-E2E-FX-002, TC-UNIT-FX-012
- **DoD:**
  - [ ] `pnpm i18n:check` xanh; axe sạch; NVDA đọc được
- **Trạng thái:** Todo

## T-L03-12 — Hiệu chỉnh hằng [ƯỚC LƯỢNG] + duyệt thẩm mỹ + verification
- **Refs:** spec §9 Q1, Q3, Q7, AC-L03-08
- **Depends:** T-L03-08, T-L03-11
- **Files:** `specs/features/SPEC-L03-effects/verification.md`, `specs/features/SPEC-L03-effects/contracts/effects-math.md` (chỉ cập nhật hằng trước Approved)
- **Mô tả:** Imaging + Trend Curator so với ảnh phim quét CC0; chốt hằng, tăng `impl_version`; điền verification + RTM.
- **Routing:** model=human · effort=medium · agent=— (Imaging Lead + Trend Curator)
- **Test trước:** TC-GOLD-FX-006 (duyệt mắt 12 texture)
- **DoD:**
  - [ ] Hằng chốt có bằng chứng; verification ký
- **Trạng thái:** Todo
