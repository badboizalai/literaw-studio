---
id: TASKS-P06
spec: SPEC-P06
status: Active
---
# Tasks — SPEC-P06 Tone curve (N09)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** (commit test đỏ trước cài đặt) và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `CurveConsts`; không đọc/chép mã GPL (darktable, RawTherapee) — PR có mục **"Nguồn tham khảo"** (spec này + Fritsch & Carlson 1980, Fritsch & Butland 1984); không cập nhật golden để ép xanh; i18n vi+en cùng PR khi thêm key; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

**Routing (SDD §7.2):** Opus = toán/thiết kế số học, spike, review; Sonnet = cài đặt CPU/GPU/IPC; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 03, 04}`; `{03, 04} → 05 → 06 → 07`; `05 → 08`; `03 → 09`; `05 → 10`; `{07, 10} → 11`; `07 → 12`; `05 → 13`; `{11, 12} → 14`; tất cả → 15. Liên spec: **T-P05-03 → T-P06-02**; **T-P04-07 (Mega-Pass) + T-P04-10 (transfer.wgsl) + T-P05-04 (DRT WGSL) → T-P06-07**; **T-P06-10 → IMP-UI-007 (U03)**; **T-P06-09 → SPEC-L01 (Amount)**.

## T-P06-01 — Contracts: `CurveParamsGpu`, `CurveConsts`, `CurveSamples`, khung module + test offset naga
- **Refs:** `contracts/curve_types.rs`, `contracts/curve_uniforms.wgsl`, REQ-P06-10
- **Depends:** T-P02-01, T-P05-01
- **Files:** `crates/literaw-core/src/nodes/curve/mod.rs`, `crates/literaw-core/src/nodes/mod.rs` (export `pub mod curve;`), `crates/literaw-gpu/shaders/color/curve.wgsl` (khai báo struct), `crates/literaw-core/tests/curve_layout.rs`
- **Mô tả:** Tạo kiểu theo contract, `is_identity` cho params mặc định, struct GPU 32 B khớp WGSL (kiểm offset bằng `naga` trong `literaw-core`, cùng mẫu T-P05-01).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-CRV-007 (size_of `CurveParamsGpu` = 32; offset = naga reflect; `is_identity(default)` = true)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #120)

## T-P06-02 — `literaw-color::curvespace` Π / Π⁻¹ (CPU) + `perceptual_luma` / `perceptual_luma_inv`
- **Refs:** REQ-P06-01, REQ-P06-02, REQ-P06-14, AC-P06-01, plan §2.3
- **Depends:** T-P06-01, T-P05-03, T-P04-01
- **Files:** `crates/literaw-color/src/curvespace.rs`, `crates/literaw-color/src/lib.rs` (export `pub mod curvespace;`), tests
- **Mô tả:** encode/decode theo plan §2.3 (s, r, kẹp w, sàn pow 1e-20, NaN→0), `perceptual_luma` và `perceptual_luma_inv` (Ψ⁻¹) dùng chung P07/P08/P09.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CRV-001 (round-trip lưới 33³ log-spaced [−2⁻⁴, 2¹⁶] ≤ 1e-5; xám → 0,4667 ± 1e-4; s > 1 khôi phục; NaN/Inf → hữu hạn; `perceptual_luma` / `perceptual_luma_inv` round-trip ≤ 1e-5)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #153, CHG-0026)

## T-P06-03 — PCHIP + `check_points` (validate P02)
- **Refs:** REQ-P06-03, REQ-P06-04, AC-P06-02, AC-P06-03, plan §2.4
- **Depends:** T-P06-01
- **Files:** `crates/literaw-core/src/nodes/curve/pchip.rs`, `crates/literaw-core/src/params/validate.rs` (chỉ nhánh `curve`: bổ sung `single_point` sau kiểm tra khoảng và `splits` `strictly_increasing`, giữ tương thích TC-UNIT-PARAM-004), tests
- **Mô tả:** Hệ số góc Fritsch–Butland, đầu mút 3 điểm, Hermite, hằng ngoài; không từ chối y giảm (Q-P06-02); lỗi validate đúng quy ước `ParamError` JSON Pointer.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-001, -002, -003, -004 (proptest 10⁴), TC-UNIT-CURVE-005, TC-UNIT-CRV-002 (patch lỗi `max_items`/`single_point`/`strictly_increasing`/`Range`/`NonFinite` + `splits` không tăng ⇒ `E_INVALID_ARG` + JSON Pointer; y giảm hợp lệ)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #167)

## T-P06-04 — Parametric curve (9 nút, λ, clamp Δ_s)
- **Refs:** REQ-P06-05, AC-P06-04, plan §2.5
- **Depends:** T-P06-03
- **Files:** `crates/literaw-core/src/nodes/curve/parametric.rs`, tests
- **Mô tả:** Dựng nút, PCHIP, trả None khi mọi a = 0.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review chứng minh đơn điệu)
- **Test trước:** TC-UNIT-CRV-003 (proptest 10⁴: P(0)=0, P(1)=1, tăng nghiêm ngặt lưới 4096; Shadows +100 ⇒ P(0,125) = 0,175)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #210)

## T-P06-05 — `CurveResolved`: Fade, hợp thành, bake 3×4096, `lut_lookup`
- **Refs:** REQ-P06-06, REQ-P06-07, REQ-P06-08, REQ-P06-10, AC-P06-05, AC-P06-06, plan §2.6–2.7
- **Depends:** T-P06-03, T-P06-04
- **Files:** `crates/literaw-core/src/nodes/curve/{mod,bake}.rs`, tests
- **Mô tả:** `from_params`, `eval_channel` f64, `bake`, tra tuyến tính + ngoại suy.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-006 (bake vs trực tiếp), TC-UNIT-CRV-004 (Fade b, L(0), L(1); preset `vn-kem-01` không giảm)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (CHG-0035)

## T-P06-06 — N09 CPU NodeExec (áp trên ảnh, kênh độc lập, skip trung tính)
- **Refs:** REQ-P06-09, REQ-P06-10, REQ-P06-14, AC-P06-07, AC-P06-08
- **Depends:** T-P06-02, T-P06-05, T-P02-10
- **Files:** `crates/literaw-core/src/nodes/curve/node.rs`, tests
- **Mô tả:** NodeExec CPU (rayon theo hàng, thứ tự xác định), span `node{id:N09}`, đếm `clamped_out`/`nonfinite_in` (debug).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-007 (kênh khác bit-identical trong Π), TC-INT-CRV-001 (trung tính ⇒ skipped, key passthrough)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #230)

## T-P06-07 — WGSL `curve.wgsl` trong Mega-Pass / pass riêng trước N10 + parity GPU vs CPU
- **Refs:** REQ-P06-13, REQ-P06-14, AC-P06-11, IMP-GPU-008
- **Depends:** T-P06-06, T-P04-07, T-P04-10, T-P05-04
- **Files:** `crates/literaw-gpu/shaders/color/curve.wgsl`, `crates/literaw-gpu/shaders/color/color_mega.wgsl` (chỉ nhánh `HAS_CURVE`), `crates/literaw-gpu/tests/curve_parity.rs`
- **Mô tả:** Hàm `curve_apply`, `perceptual_luma`, `perceptual_luma_inv` (dùng `color/common.wgsl` và `color/transfer.wgsl`), storage buffer LUT, override `HAS_CURVE`; fuse vào Mega-Pass khi N10/N10D trung tính, pass riêng trước N10 khi N10/N10D bật; kiểm fused vs unfused.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-PIPE-004 (phần curve), TC-INT-PIPE-019 (NaN/Inf stress), fused vs unfused ΔE00 < 0,05
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #359)

## T-P06-08 — Cache key Mega-Pass (`blake3(lut)`, `crv-v1.0`, `drt-v1.0`)
- **Refs:** REQ-P06-10, plan §2.10
- **Depends:** T-P06-05, T-P02-09
- **Files:** `crates/literaw-core/src/nodes/curve/key.rs`, tests
- **Mô tả:** Khóa theo nội dung LUT (hai params tương đương ⇒ cùng khóa).
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-CRV-001 (A→B→A trúng cache; đổi splits khi parametric = 0 ⇒ cùng khóa)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #278)

## T-P06-09 — `lerp_points` (Amount) cho SPEC-L01
- **Refs:** REQ-P06-11, AC-P06-09, plan §2.8, FR-119
- **Depends:** T-P06-03
- **Files:** `crates/literaw-core/src/nodes/curve/lerp.rs`, tests
- **Mô tả:** Hợp tập x, lấy mẫu lại 16 điểm, kẹp + max tích lũy khi t > 1.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-CRV-005 (t = 0/0,5/1/2; ≤ 16 điểm; không giảm)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #283)

## T-P06-10 — IPC `curve_sample` (tauri-specta) + bench
- **Refs:** REQ-P06-12, AC-P06-10
- **Depends:** T-P06-05, T-F04-03, T-F04-04
- **Files:** `crates/literaw-app/src/develop/curve_commands.rs`, `crates/literaw-app/src/ipc/{commands,mod}.rs` (đăng ký vào `collect_commands!`, plain `#[tauri::command]`, không `#[specta::specta]` — DEC-162), `ui/src/lib/ipc/bindings.ts` (sinh), `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` (sinh), tests, benches
- **Mô tả:** Lệnh không trạng thái bọc `ipc_guard`, validate đầu vào (lỗi ⇒ `E_INVALID_ARG`), trả 4 × 257 mẫu dùng chung code bake.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-CRV-006 (khớp bake ≤ 1e-6; curve lỗi ⇒ `E_INVALID_ARG`), TC-PERF-CRV-001 (≤ 1 ms), `cargo run -p gen-contracts && git diff --exit-code`
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #284)

## T-P06-11 — Golden: preset fade VN, curve B fade xanh, bộ R30 (G1/G2)
- **Refs:** AC-P06-05, AC-P06-07, AC-P06-11
- **Depends:** T-P06-07, T-P02-12
- **Files:** `crates/literaw-testkit/tests/curve_golden.rs`, `testdata/golden/curve/manifest.json`
- **Mô tả:** Tạo golden dùng harness của T-P02-12 (PR riêng, Color Scientist duyệt), ngưỡng 04 §4 Curve.
- **Routing:** model=haiku · effort=medium · agent=test-writer (người duyệt golden: Imaging)
- **Test trước:** TC-GOLD-CRV-001, TC-GOLD-CRV-002, TC-GOLD-CRV-003
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #362)

## T-P06-12 — Benchmark Tier A/B/C + e2e kéo điểm curve → frame
- **Refs:** REQ-P06-15, AC-P06-12
- **Depends:** T-P06-07
- **Files:** `crates/literaw-core/benches/curve.rs`, `crates/literaw-gpu/benches/mega_curve.rs`, `e2e/perf/curve_drag.spec.ts`
- **Mô tả:** criterion bake/N09; e2e p95 frame; baseline hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-CRV-002
- **DoD:** DoD chung + benchmark trong budget.
- **Trạng thái:** Done (PR #367)

## T-P06-13 — i18n + tooltip 4 trường + guide: parametric 4 slider, splits, monotone_lock, reset_channel
- **Refs:** spec §6, Q-P06-03
- **Depends:** T-P06-05, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md` (mục `#duong-cong`)
- **Mô tả:** Thêm 7 key mới (vi trước, en cùng PR), cập nhật mục guide `#duong-cong`; Opus review thuật ngữ.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` có 7 key mới (parity vi/en, `tooltip_short` ≤ 80 ký tự — DEC-010, `guide_anchor` hợp lệ `04-mau-sac-hsl-color-grading#duong-cong`)
- **DoD:** DoD chung + i18n vi+en.
- **Trạng thái:** Done (PR #320)

## T-P06-14 — Spike S-P06-1 (timebox 0,5 ngày): tinh chỉnh λ, b và xác nhận thứ tự hợp thành trên G7 + preset VN/CN
- **Refs:** Q-P06-04, Q-P06-05, plan §6
- **Depends:** T-P06-11, T-P06-12
- **Files:** `spikes/curve-tuning/**` (trên main, CHG-014), `specs/features/SPEC-P06-tone-curve/verification.md` (§3 báo cáo spike)
- **Mô tả:** Đo hành vi λ/b và xác nhận cảm nhận thứ tự `C_c ∘ F ∘ C_rgb ∘ P` trước mốc đóng băng Beta (S8); chỉ ghi số liệu, không chép đường cong sản phẩm khác.
- **Routing:** model=opus · effort=high · agent=spec-writer + reviewer (Imaging duyệt thẩm mỹ)
- **Test trước:** kịch bản đo (10 ảnh G7 + preset `presets_vn.json`/`presets_cn.json`, 3 người chấm mù)
- **DoD:** DoD chung + báo cáo spike.
- **Trạng thái:** In Progress (PR #387) — công cụ `spikes/curve-tuning` và báo cáo số liệu xong (`verification.md` §3); còn chấm mù 3 người trên 10 ảnh trung tính (repo chưa có G7) và Imaging ký trước khi đóng băng λ, b, thứ tự.

## T-P06-15 — CHG đề xuất cho P02 (5 key i18n parametric) + danh mục TC QA + Verification + RTM
- **Refs:** Q-P06-03, mọi AC-P06-*
- **Depends:** T-P06-01, T-P06-02, T-P06-03, T-P06-04, T-P06-05, T-P06-06, T-P06-07, T-P06-08, T-P06-09, T-P06-10, T-P06-11, T-P06-12, T-P06-13, T-P06-14
- **Files:** `specs/changes/CHG-<n>-p02-curve-i18n.md`, `specs/features/SPEC-P06-tone-curve/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Soạn CHG cập nhật `x-literaw.i18n` của 5 lá parametric trong P02 `params.schema.json` (Q-P06-03) và đăng ký danh mục TC mới của P06 vào `docs/08-qa/`; tổng hợp `verification.md`; cập nhật RTM (`FR-034..037`, `FR-119` phần `lerp_points` → `SPEC-P06`).
- **Routing:** model=opus · effort=medium · agent=spec-writer + reviewer
- **Test trước:** `cargo run -q -p speclint -- check specs docs` 0 lỗi; `verification.md` có đủ `AC-P06-01..12` và toàn bộ TC mới.
- **DoD:** DoD chung.
- **Trạng thái:** Done (PR #400)
- **Chi phí agent (ghi sau):** tokens/thời gian

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-CRV-001…007, TC-INT-CRV-001, TC-GOLD-CRV-001…003, TC-PERF-CRV-001…002. TC dùng lại: TC-UNIT-CURVE-001…007, TC-INT-PIPE-004, TC-INT-PIPE-019.
