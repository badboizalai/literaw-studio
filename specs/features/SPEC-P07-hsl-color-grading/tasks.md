---
id: TASKS-P07
spec: SPEC-P07
status: Active
---
# Tasks — SPEC-P07 HSL 8 dải + Color grading (N11, N12)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `HslConsts`/`GradingConsts`; không đọc/chép mã GPL (darktable color balance rgb, RawTherapee) — PR có mục **"Nguồn tham khảo"**; không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

**Routing (SDD §7.2):** Opus = toán/spike/review; Sonnet = cài đặt; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 06}`; `02 → 03 → 04 → 05`; `06 → 07 → 08`; `{05, 08} → 09`; `03 → 10 → 11`; `{02, 06} → 12`; `09 → {13, 14}`; `{13, 14} → 15`; tất cả → 16. Liên spec: **T-P02-01, T-P04-01 → T-P07-01**; **T-P04-05 → T-P07-02**; **T-P05-15, T-P02-10 → T-P07-04**; **T-P05-19, T-P04-07, T-P04-10 → T-P07-05**; **T-P06-02 → T-P07-06** (L_p CPU); **T-P06-07 → T-P07-09** (L_p WGSL); **T-P06-06, T-P10-08, T-F04-03 → T-P07-10**; **T-P02-24 → T-P07-12** (`lerp_polar`); **T-F05-02 → T-P07-15**.

## T-P07-01 — Contracts: `HslParamsGpu` (224 B), `GradingParamsGpu` (96 B), `ColorSample`, khung module
- **Refs:** `contracts/hsl_types.rs`, `contracts/hsl_uniforms.wgsl`, REQ-P07-08
- **Depends:** T-P02-01, T-P04-01
- **Files:** `crates/literaw-core/src/nodes/mod.rs`, `crates/literaw-core/src/nodes/{hsl,grading}/mod.rs`, `crates/literaw-gpu/shaders/color/{hsl,grading}.wgsl` (struct), `crates/literaw-gpu/tests/hsl_layout.rs`
- **Mô tả:** Kiểu theo contract, `is_identity` cho params mặc định.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-HSL-006 (size/offset naga; `is_identity(default)`)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** In Review (PR #114) — naga pass; core unit test chưa chạy trên máy này

## T-P07-02 — `BandCenters::compute` + `band_weights` + `chroma_gate`
- **Refs:** REQ-P07-02, REQ-P07-03, REQ-P07-04, REQ-P07-09, AC-P07-01, AC-P07-02, AC-P07-06
- **Depends:** T-P07-01, T-P04-05
- **Files:** `crates/literaw-core/src/nodes/hsl/bands.rs`, tests
- **Mô tả:** Tâm dải từ HSV sRGB (f64), trọng số cos², gate smoothstep.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review)
- **Test trước:** TC-UNIT-HSL-001 (bảng tâm ±0,1°), TC-UNIT-CURVE-008, TC-UNIT-CURVE-009, TC-UNIT-CURVE-010 (DEC-037: w_Cam(48° Lab) ≥ 0,55)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #126)

## T-P07-03 — HSL H/S/L CPU + chứng minh không gập (property)
- **Refs:** REQ-P07-05, REQ-P07-06, REQ-P07-07, AC-P07-03, AC-P07-04
- **Depends:** T-P07-02
- **Files:** `crates/literaw-core/src/nodes/hsl/mod.rs`, tests
- **Mô tả:** Công thức plan §2.4; xám bit-identical; Lum nhân tuyến tính giữ chromaticity.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-HSL-002, TC-UNIT-HSL-003 (proptest 10⁴, đạo hàm ≥ 0,05; Cam +100 = +17,1°)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #133)

## T-P07-04 — N11 NodeExec CPU (vibsat P05 → HSL), skip trung tính, NaN
- **Refs:** REQ-P07-01, REQ-P07-08, REQ-P07-15, AC-P07-01, AC-P07-05, AC-P07-11
- **Depends:** T-P07-03, T-P05-15, T-P02-10
- **Files:** `crates/literaw-core/src/nodes/hsl/node.rs`, tests
- **Mô tả:** Thứ tự vibrance → saturation → HSL; span `node{id:N11}`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-011 (identity ΔE00 < 0,01), TC-INT-HSL-001 (skipped), TC-INT-PIPE-019 (CPU)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #158)

## T-P07-05 — WGSL `hsl.wgsl` + lắp `vibsat_apply` vào Mega-Pass + parity
- **Refs:** REQ-P07-01, REQ-P07-17, AC-P07-13, IMP-GPU-008
- **Depends:** T-P07-04, T-P05-19, T-P04-07, T-P04-10
- **Files:** `crates/literaw-gpu/shaders/color/hsl.wgsl`, `crates/literaw-gpu/shaders/color/color_mega.wgsl` (nhánh `HAS_HSL`/`HAS_VIBSAT`), `crates/literaw-gpu/tests/hsl_parity.rs`
- **Mô tả:** Hàm `hsl_apply`, dùng chung Oklab với vibsat; fused vs unfused.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-PIPE-004 (phần HSL), fused vs unfused ΔE00 < 0,05, TC-INT-PIPE-019 (GPU)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #342)

## T-P07-06 — Grading: `zone_masks`, `wheel_dir` CPU
- **Refs:** REQ-P07-12, REQ-P07-13, AC-P07-08, AC-P07-09
- **Depends:** T-P07-01, T-P06-02
- **Files:** `crates/literaw-core/src/nodes/grading/masks.rs`, tests
- **Mô tả:** Mặt nạ plan §2.7 (chuẩn hóa Σ), dir hue wheel kiểu LR.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-013 (Σ = 1, đạo hàm bị chặn, balance dịch biên), TC-UNIT-CG-001 (hướng tint ± 0,5°, bất biến phơi sáng)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #348)

## T-P07-07 — Grading tint + lum CPU + property đơn điệu ramp
- **Refs:** REQ-P07-13, REQ-P07-14, AC-P07-09, AC-P07-10
- **Depends:** T-P07-06
- **Files:** `crates/literaw-core/src/nodes/grading/mod.rs`, tests
- **Mô tả:** Plan §2.8–2.10; nếu property fail ⇒ dừng, báo Opus (điều chỉnh λ_L/τ_min theo spike).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CG-002 (proptest 10⁴: độ dốc log-log ≥ 0,25)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #360)

## T-P07-08 — N12 NodeExec CPU + skip trung tính
- **Refs:** REQ-P07-08, REQ-P07-15, AC-P07-05
- **Depends:** T-P07-07, T-P02-10
- **Files:** `crates/literaw-core/src/nodes/grading/node.rs`, tests
- **Mô tả:** Span `node{id:N12}`; blending/balance-only ⇒ skipped.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-HSL-001 (phần N12)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #369)

## T-P07-09 — WGSL `grading.wgsl` trong Mega-Pass + parity + banding gradient
- **Refs:** REQ-P07-14, REQ-P07-17, AC-P07-10, AC-P07-13
- **Depends:** T-P07-05, T-P07-08, T-P06-07
- **Files:** `crates/literaw-gpu/shaders/color/grading.wgsl`, `crates/literaw-gpu/shaders/color/color_mega.wgsl` (nhánh `HAS_GRADING`), `crates/literaw-gpu/tests/grading_parity.rs`
- **Mô tả:** Hàm `grading_apply`; L_p qua `perceptual_luma` (P06).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-004 (đủ chuỗi curve+HSL+grading), TC-GOLD-CG-001 (banding)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #382)

## T-P07-10 — IPC `dev_color_sample` (đọc cache N08 + N09 CPU, map view→source)
- **Refs:** REQ-P07-10, AC-P07-07
- **Depends:** T-P07-03, T-P06-06, T-P10-08, T-F04-03
- **Files:** `crates/literaw-app/src/develop/color_sample_commands.rs`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/src/ipc/mod.rs` (đăng ký `collect_commands!`, `DEC-162`), `crates/literaw-app/tests/color_sample_ipc.rs`
- **Mô tả:** Readback ô ≤ 17², trung bình Oklab, trọng số; bọc `ipc_guard_with_request`, không `#[specta::specta]`; lỗi ngoài ảnh/radius (`E_INVALID_ARG`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-HSL-002 (≤ 10 ms; w_Cam ≥ w_Đỏ trên má G3; lỗi out_of_bounds/radius)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #270; chưa có pipeline publish khung N08 và chưa đo trên G3)

## T-P07-11 — `hsl_tat_patch` (phân bổ delta theo trọng số) + coalesceKey "tat"
- **Refs:** REQ-P07-11, AC-P07-07, Q-P07-06
- **Depends:** T-P07-10
- **Files:** `crates/literaw-core/src/nodes/hsl/tat.rs`, `crates/literaw-app/src/develop/color_sample_commands.rs`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/src/ipc/mod.rs`, tests
- **Mô tả:** Hàm thuần + lệnh IPC; ngưỡng `w_k ≥ 0,1`, kẹp [−100, 100], `max_j w_j < 0,1` trả patch rỗng.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-HSL-004 (kể cả biên xám `max_j w_j < 0,1 ⇒ patch rỗng`)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #315)

## T-P07-12 — Amount: lerp số + `lerp_wheel` (vector cực)
- **Refs:** REQ-P07-16, AC-P07-12, REQ-P02-42 (CHG-007)
- **Depends:** T-P07-02, T-P07-06, T-P02-24
- **Files:** `crates/literaw-core/src/nodes/grading/lerp.rs`, tests
- **Mô tả:** Plan §2.11 trên `literaw_core::params::Wheel`; dùng bởi SPEC-L01.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-HSL-005 (Amount 50/200; wheel (30°,10)→(190°,8) ⇒ (77,8°; 1,85))
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #366)

## T-P07-13 — Golden: HSL sweep (G1), da DEC-037 (G3), preset R40 VN/CN, `skin_shift`
- **Refs:** AC-P07-06, AC-P07-13, plan §2.12
- **Depends:** T-P07-09, T-P02-12
- **Files:** `crates/literaw-golden/tests/hsl_grading.rs`, `crates/literaw-testkit/src/skin_shift.rs`, `testdata/golden/hsl/manifest.json`
- **Mô tả:** Golden (PR riêng, Imaging duyệt), đo da ΔH/ΔC.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-HSL-001, TC-GOLD-HSL-002, TC-GOLD-CG-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #401)

## T-P07-14 — Benchmark Tier A/B/C + e2e slider HSL/wheel → frame
- **Refs:** REQ-P07-18, AC-P07-14
- **Depends:** T-P07-09
- **Files:** `crates/literaw-gpu/benches/mega_hsl.rs`, `e2e/perf/hsl_drag.spec.ts`
- **Mô tả:** criterion + e2e p95; baseline 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-HSL-001
- **DoD:** DoD chung + benchmark trong budget.
- **Trạng thái:** Done (PR #414) — bench + e2e đã thêm; số liệu llvmpipe vượt budget, cần đo Tier B (xem verification.md)

## T-P07-15 — i18n + tooltip + guide (`edit.hsl.tat`, `edit.grading.link_preview`) + Spike S-P07-1
- **Refs:** spec §6, Q-P07-04, Q-P07-05
- **Depends:** T-P07-13, T-P07-14, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md` (`#hsl`, `#color-grading`), `spikes/hsl-tuning/**` (trên main, CHG-014)
- **Mô tả:** Key mới vi/en (`edit.hsl.tat`, `edit.grading.link_preview`; trục wheel giữ `i18n = null` dùng key cha theo Q-P07-05); spike tinh chỉnh hằng (Trend Curator + Imaging chấm mù 31 preset), chỉ ghi số liệu.
- **Routing:** model=opus · effort=high · agent=spec-writer + i18n-translator (Imaging/Trend Curator duyệt)
- **Test trước:** `pnpm i18n:check` (đủ 4 trường vi/en cho `edit.hsl.tat`, `edit.grading.link_preview`, anchor `#hsl`/`#color-grading`); kịch bản chấm spike `S-P07-1`
- **DoD:** DoD chung + i18n vi+en + báo cáo spike.
- **Trạng thái:** Done (PR #429)

## T-P07-16 — CHG đồng bộ hậu kỳ (danh mục TC `docs/08-qa`, đối chiếu `TC-UNIT-CURVE-010` DEC-037, hằng số từ spike nếu đổi) + Verification + RTM
- **Refs:** Q-P07-01, Q-P07-04, Q-P07-06, mọi AC-P07-*
- **Depends:** T-P07-01, T-P07-02, T-P07-03, T-P07-04, T-P07-05, T-P07-06, T-P07-07, T-P07-08, T-P07-09, T-P07-10, T-P07-11, T-P07-12, T-P07-13, T-P07-14, T-P07-15
- **Files:** `specs/changes/CHG-<n>-p07-hsl-grading-alignment.md`, `specs/features/SPEC-P07-hsl-color-grading/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Đồng bộ danh mục TC mới P07 vào `docs/08-qa`, đối chiếu `TC-UNIT-CURVE-010` theo DEC-037(1), ghi nhận kết quả spike `S-P07-1` / CHG hậu kỳ hợp nhất `ops::skin` sau P08 (`DEC-058`); cập nhật `verification.md` và RTM FR-038/039/042/043/044 → SPEC-P07.
- **Routing:** model=opus · effort=medium · agent=spec-writer + reviewer
- **Test trước:** `cargo run -q -p speclint -- check specs docs` (0 lỗi); kiểm đủ 14 dòng `AC-P07-01..14` + `TC-UNIT-HSL-006` trong `verification.md` và ánh xạ FR-038/039/042/043/044 trong `04_RTM.md`
- **DoD:** DoD chung.
- **Trạng thái:** Done (PR #453)
- **Chi phí agent (ghi sau):** tokens/thời gian

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-HSL-001…006, TC-UNIT-CG-001…002, TC-INT-HSL-001…002, TC-GOLD-HSL-001…002, TC-GOLD-CG-001…002, TC-PERF-HSL-001. TC dùng lại: TC-UNIT-CURVE-008…011, TC-UNIT-CURVE-013, TC-INT-PIPE-004, TC-INT-PIPE-019. TC đối chiếu thêm: TC-UNIT-CURVE-010 (đã cập nhật sang Oklab 58° ±22° bởi Q-P05-09; bổ sung đối chiếu DEC-037(1) tại T-P07-16).
