---
id: TASKS-R03
spec: SPEC-R03
status: Draft
---
# Tasks — SPEC-R03 (Đều màu da, khử đỏ, tông da)

Routing SDD §7.2: toán màu/WGSL = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; fixture/test từ AC, i18n = Haiku; BAP, duyệt golden, duyệt nội dung đạo đức = human. **DoD chung:** như SPEC-R01 tasks (test trước, fmt/clippy, không `unwrap()`, CPU tham chiếu, không log thống kê màu da, không ảnh chưa release, cập nhật RTM/verification). **Chặn bởi:** R01 T-R01-02 (NG, ROI), T-R01-03 (`SkinMetrics`), T-R01-09 (tích hợp N15), P08 (`protect_weight`), P07 (`skin_shift`), M04 (`face_skin`, `body_skin`).

```mermaid
flowchart LR
  01-->02-->03-->04
  02-->05
  02-->06
  04-->07
  05-->07
  06-->07-->08-->09-->10
  08-->11
  09-->12
  10-->12
```

## T-R03-01 — Kiểu lớp, schema, bảng preset, mặc định level/ngữ cảnh
- **Refs:** REQ-R03-06, REQ-R03-13, REQ-R03-21, contracts/skin_tone_types.rs, contracts/skin_tone.schema.json, contracts/tone-presets.md
- **Depends:** T-R01-01
- **Files:** `crates/literaw-retouch/src/tone/{params,preset,defaults}.rs`, `crates/literaw-retouch/tests/tone_params.rs`, `tools/gen-contracts/`
- **Mô tả:** Kiểu `SkinEvenParams`, `SkinRednessParams`, `SkinToneParams`, `TonePreset`, `ApplyTo`, `PresetDef`, `ToneCaps`; bảng `TABLE` có `impl_version`; mặc định §6.1 (level + ngữ cảnh, `skinTone` → preset).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-071 (serde round-trip; schema sinh = contract; preset lưu id; mặc định `keep`)
- **DoD:**
  - [ ] Code + test xanh; gen-contracts sạch
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R03-02 — Fixture SYN-TONE (4 nhóm Monk) + test từ AC
- **Refs:** AC-R03-02, AC-R03-03, AC-R03-04, AC-R03-05, AC-R03-06, plan §4
- **Depends:** T-R03-01
- **Files:** `crates/literaw-golden/fixtures/syn_tone/`, `crates/literaw-retouch/tests/tone_*.rs`
- **Mô tả:** Sinh tất định da tổng hợp L* 75/62/48/32 với loang a/b, mảng đỏ, mạch mảnh, lệch vùng, mặt–cổ ΔE 7; viết test đỏ cho TC-UNIT-SKIN-070…075.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** chính task này (test đỏ trước khi có code)
- **DoD:**
  - [ ] Fixture tất định (hash cố định)
  - [ ] Test biên dịch, đỏ đúng lý do
- **Trạng thái:** Todo

## T-R03-03 — Preset LCh + trần + effective_amount (CPU) + spike bảng preset
- **Refs:** REQ-R03-06, REQ-R03-07, REQ-R03-08, REQ-R03-10, AC-R03-05, AC-R03-06, Q1, Q8
- **Depends:** T-R03-02
- **Files:** `crates/literaw-retouch/src/tone/{preset,caps}.rs`, `docs/notes/spike-tone-presets.md`
- **Mô tả:** `apply_tone_lch`, làm dịu highlight `cream`, sàn C, kẹp Δh_ab/κ theo pixel, `effective_amount` theo `ctx.max_delta_L`; spike đo 5 preset trên 30 mặt G3 + SYN-TONE, báo cáo cho Q1/Q8.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-074, TC-UNIT-SKIN-075
- **DoD:**
  - [ ] Công thức ± 1e-5; trần đạt mọi A (proptest)
  - [ ] Báo cáo spike gửi Imaging + Trend Curator
- **Trạng thái:** Todo

## T-R03-04 — Áp `skin_tone` với `protect_weight`, `apply_to`, ΔE mặt–cổ
- **Refs:** REQ-R03-01, REQ-R03-09, REQ-R03-20, AC-R03-01, AC-R03-03
- **Depends:** T-R03-03, T-R01-02
- **Files:** `crates/literaw-retouch/src/tone/apply.rs`, `crates/literaw-retouch/tests/tone_apply.rs`
- **Mô tả:** Trọng số `w = α_skin·protect_weight` (P08), `all_skin`/`face_only`, suy biến khi thiếu `body_skin`; bit-identical khi w·Δ = 0; đo ΔE00 mặt–cổ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-070, TC-GOLD-SKIN-071 (phần preset)
- **DoD:**
  - [ ] Test xanh; dùng `protect_weight` của P08, không định nghĩa lại
- **Trạng thái:** Todo

## T-R03-05 — Thống kê màu da theo mặt + `skin_even` (CPU)
- **Refs:** REQ-R03-02, REQ-R03-03, REQ-R03-04, REQ-R03-11, REQ-R03-18, AC-R03-02, AC-R03-03
- **Depends:** T-R03-02, T-R01-02
- **Files:** `crates/literaw-retouch/src/tone/{stats,even}.rs`, `crates/literaw-retouch/tests/tone_even.rs`
- **Mô tả:** `SkinColorStats` (a_r, b_r, σ̂_a, q90, trung vị cổ) trên ROI giảm mẫu; NG 0,02/0,08·W_f; `keep_flush` vùng gò má; `body_match` với suy giảm theo khoảng cách, kẹp ΔL ±0,04.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-072, TC-GOLD-SKIN-070, TC-GOLD-SKIN-071
- **DoD:**
  - [ ] L không đổi (≤ 1e-6) ngoài `body_match`; giảm chênh vùng ≥ 30 % ở 70
- **Trạng thái:** Todo

## T-R03-06 — `skin_redness` (CPU)
- **Refs:** REQ-R03-05, REQ-R03-12, AC-R03-04
- **Depends:** T-R03-05
- **Files:** `crates/literaw-retouch/src/tone/redness.rs`, `crates/literaw-retouch/tests/tone_redness.rs`
- **Mô tả:** Nền loại điểm đỏ (ν), chi tiết 0,004·W_f, đỏ dư, cổng hue, `keep_flush`, kẹp a' ≥ a_b.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-073, TC-GOLD-SKIN-072
- **DoD:**
  - [ ] Giảm 50–90 % ở 100; ΔL* ≤ 0,5; ω = 0 bit-identical
- **Trạng thái:** Todo

## T-R03-07 — Kernel WGSL (even, redness, tone) + parity CPU
- **Refs:** REQ-R03-18, REQ-R03-19, AC-R03-12
- **Depends:** T-R03-04, T-R03-05, T-R03-06
- **Files:** `crates/literaw-gpu/src/kernels/tone/{even,redness,tone}.wgsl`, `crates/literaw-gpu/tests/tone_parity.rs`
- **Mô tả:** Uniform 48 B `SkinToneUniforms`; 1 pass gộp khi cùng mặt; f32.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-072 (GPU vs CPU p99 ≤ 0,05)
- **DoD:**
  - [ ] Parity đạt trên Tier A/B/C (WARP cho CI)
- **Trạng thái:** Todo

## T-R03-08 — Tích hợp N15: thứ tự lớp, cache thống kê, tile export, SkinMetrics
- **Refs:** REQ-R03-15, REQ-R03-18, REQ-R03-20, AC-R03-09, AC-R03-12, AC-R03-13
- **Depends:** T-R03-07, T-R01-03, T-R01-09
- **Files:** `crates/literaw-retouch/src/n15/tone_stage.rs`, `crates/literaw-retouch/tests/n15_tone.rs`
- **Mô tả:** Chèn theo thứ tự `skin-common.md` §6; cache thống kê theo DEC-033; tile = full; `SkinMetrics.{mean_dlab, face_neck_de, tone_preset, tone_amount}` qua `skin_shift` P07; bỏ qua mặt low_confidence.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-071, TC-INT-SKIN-072, TC-INT-SKIN-073
- **DoD:**
  - [ ] tile vs full ≤ 0,1; preview vs export p95 ≤ 1,0
- **Trạng thái:** Todo

## T-R03-09 — IPC: `ret_apply_auto{skinTone}`, `ret_layer_upsert`, ngữ cảnh
- **Refs:** REQ-R03-13, REQ-R03-14, AC-R03-08, Q6
- **Depends:** T-R03-08, T-R01-10
- **Files:** `src-tauri/src/commands/retouch.rs`, `src-tauri/tests/ret_tone.rs`
- **Mô tả:** Mở rộng `skinTone` `'cream'|'honey'`; không tự áp preset khi thiếu `skinTone`; `newborn`/`corporate`; lý do `ctx_blocked`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-070
- **DoD:**
  - [ ] tauri-specta sinh kiểu; test xanh
- **Trạng thái:** Todo

## T-R03-10 — UI nhóm Màu da + i18n vi/en + tooltip + a11y
- **Refs:** REQ-R03-22, AC-R03-14, Q3
- **Depends:** T-R03-09, T-R01-11
- **Files:** `ui/src/lib/panels/retouch/SkinTone.svelte`, `locales/vi.json`, `locales/en.json`, `ui/tests/skin_tone.spec.ts`
- **Mô tả:** Slider amount/keep_flush/body_match, radio preset, `apply_to`; key §6.2; tooltip ≤ 80; nhãn trung tính chờ Q3.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-SKIN-071 (phần lint/a11y)
- **DoD:**
  - [ ] `pnpm i18n:check` xanh; bàn phím đủ; Content ký duyệt văn bản
- **Trạng thái:** Todo

## T-R03-11 — Golden + benchmark + riêng tư
- **Refs:** REQ-R03-10, REQ-R03-19, REQ-R03-23, AC-R03-07, AC-R03-12, AC-R03-15
- **Depends:** T-R03-08
- **Files:** `crates/literaw-golden/tests/tone.rs`, `golden/tone/`, `crates/literaw-retouch/benches/tone.rs`
- **Mô tả:** Golden G3 (mỗi lớp + preset), dải DEC-037, perf Tier A/B/C, proxy mạng + log.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-SKIN-073, TC-GOLD-SKIN-074, TC-PERF-SKIN-070, TC-INT-SKIN-074
- **DoD:**
  - [ ] Golden do người duyệt ký; không regenerate để ép xanh
- **Trạng thái:** Todo

## T-R03-12 — Công bằng Monk + BAP rút gọn mỗi preset
- **Refs:** REQ-R03-16, REQ-R03-17, AC-R03-10, AC-R03-11
- **Depends:** T-R03-09, T-R03-10
- **Files:** `docs/08-qa/reports/bias-r03.md`, `docs/08-qa/reports/bap-r03.md`
- **Mô tả:** Chạy bộ eval Monk (n ≥ 30/nhóm, CI95); BAP rút gọn ≥ 10 người xem × ≥ 10 ảnh mỗi preset; ẩn preset trượt.
- **Routing:** model=human · effort=high · agent=QA + Trend Curator
- **Test trước:** TC-GOLD-SKIN-075, TC-E2E-SKIN-070
- **DoD:**
  - [ ] Báo cáo + quyết định phát hành từng preset trong `verification.md` §4
- **Trạng thái:** Todo
