---
id: TASKS-P08
spec: SPEC-P08
status: Draft
---
# Tasks — SPEC-P08 Look/Profile LUT (N13)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `LutLimits`/`SkinBandConsts`; không đọc/chép mã GPL (RawTherapee, darktable, G'MIC) hay LUT bên thứ ba — PR có mục **"Nguồn tham khảo"** (spec này + Adobe Cube LUT Spec 1.0, Kasson et al. 1995); không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

**Routing (SDD §7.2):** Opus = toán/thiết kế số học, spike, review; Sonnet = cài đặt CPU/GPU/IPC; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 04, 06}`; `02 → {03, 11}`; `04 → 05`; `{05, 06} → 07 → 08`; `{02, 05} → 09`; `{08, 09} → 10`; `09 → 12`; `{08, 10} → 13 → 14`; tất cả → 15. Liên spec: **T-P06-02 → T-P08-06**; **T-P04-07 → T-P08-08**; **T-P08-05 → SPEC-P05 (skin band, CHG)**; **T-P08-12 → SPEC-L01** (preset kèm LUT).

## T-P08-01 — Contracts: kiểu LUT, `LookParamsGpu`, `LutRecord`, khung module + test layout
- **Refs:** `contracts/lut_types.rs`, `contracts/look_uniforms.wgsl`, `contracts/lut_record.schema.json`
- **Depends:** T-P02-01, T-F04-04
- **Files:** `crates/literaw-color/src/lut.rs` (kiểu), `crates/literaw-io/src/lut/mod.rs`, `crates/literaw-gpu/shaders/color/look.wgsl` (struct), `crates/literaw-gpu/tests/look_layout.rs`
- **Mô tả:** Tạo kiểu theo contract; `LookParamsGpu` 64 B khớp WGSL; schema `LutRecord` sinh qua gen-contracts.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-007 (size_of = 64; offset naga reflect; schema sinh = contract)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-02 — Parser + writer `.cube` (1D/3D/shaper, DOMAIN, INPUT_RANGE)
- **Refs:** REQ-P08-01, REQ-P08-02, REQ-P08-14, AC-P08-01, plan §2.3, §2.10
- **Depends:** T-P08-01
- **Files:** `crates/literaw-io/src/lut/cube.rs`, `crates/literaw-io/tests/cube.rs`, `tests/data/cube/` (tệp tổng hợp tự sinh)
- **Mô tả:** Parser theo dòng có giới hạn, lỗi `LutErrorReason`, writer shortest round-trip. Sinh CUBE-SET bằng script trong test (không tải LUT bên ngoài).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001 (40 tệp hỏng → đúng reason/line; round-trip 100 LUT)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-03 — Fuzz `cube_parse`, `hald_parse`
- **Refs:** REQ-P08-02, NFR-032, IMP-SEC-003
- **Depends:** T-P08-02
- **Files:** `fuzz/fuzz_targets/cube_parse.rs`, `fuzz/fuzz_targets/hald_parse.rs`, `.github/workflows/fuzz.yml` (thêm target)
- **Mô tả:** cargo-fuzz, corpus từ CUBE-SET; giới hạn RSS 512 MB; nightly 1 h.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-PRF-001 (chạy fuzz 10 phút trong PR, không crash/OOM)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-04 — Tetrahedral + 1D + resample (CPU)
- **Refs:** REQ-P08-04, REQ-P08-05, AC-P08-03, plan §2.5
- **Depends:** T-P08-01
- **Files:** `crates/literaw-color/src/lut.rs`, `crates/literaw-color/tests/lut_tetra.rs`
- **Mô tả:** `tetra`, `lerp1d`, `resample` theo plan; phá hòa cố định; proptest affine-exact.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-018, TC-UNIT-PRF-003 (đồng nhất N ∈ {2,17,33,65,129} ≤ 1e-6; affine ≤ 1e-6; resample ≤ 1e-3)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-05 — `skin::protect_weight` (DEC-037) CPU + WGSL dùng chung
- **Refs:** REQ-P08-09, AC-P08-06, DEC-037, plan §2.7
- **Depends:** T-P08-01, T-P04-05
- **Files:** `crates/literaw-color/src/skin.rs`, `crates/literaw-gpu/shaders/color/skin.wgsl`, tests
- **Mô tả:** Chuẩn hóa Y, Bradford D50, Lab, raised-cosine bất đối xứng, cổng C*/L_p, × mask. Hàm này sẽ thay `ops::skin` của P05 qua CHG (T-P08-15).
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-006 (w(48°,20,0,5)=1; 0 ngoài dải; liên tục; bất biến phơi sáng; CPU vs WGSL ≤ 1e-5)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-06 — Mã hóa/giải mã input_space (display_srgb, rec709_g24, scene_log)
- **Refs:** REQ-P08-06, REQ-P08-07, REQ-P08-16, AC-P08-04, plan §2.6
- **Depends:** T-P08-01, T-P06-02, T-P04-01
- **Files:** `crates/literaw-core/src/nodes/look/encode.rs`, tests
- **Mô tả:** Dùng `curvespace` (P06) + ma trận 2020↔709 (P04); ρ, δ đi vòng; NaN → 0.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-004 (đồng nhất ≤ 1e-4 tương đối trên lưới 33³ + laser Rec.2020; LUT đảo R↔B)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-07 — N13 CPU: `LookResolved::apply` (chuỗi, Amount, skin)
- **Refs:** REQ-P08-08, REQ-P08-10, REQ-P08-11, AC-P08-05, plan §2.7, §2.8
- **Depends:** T-P08-04, T-P08-05, T-P08-06
- **Files:** `crates/literaw-core/src/nodes/look/mod.rs`, tests
- **Mô tả:** Node N13 CPU; `is_identity` ⇒ skipped; chuỗi film_sim → lut.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-005 (amount 0/50/100/200; chuỗi = tuần tự ± 1e-6)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-08 — WGSL `look.wgsl` + gộp Mega-Pass + LUT texture cache (LRU 4)
- **Refs:** REQ-P08-05, REQ-P08-15, REQ-P08-17, plan §2.11
- **Depends:** T-P08-07, T-P04-07
- **Files:** `crates/literaw-gpu/shaders/color/look.wgsl`, `crates/literaw-gpu/src/lut_cache.rs`, `crates/literaw-gpu/src/megapass.rs` (đoạn N13)
- **Mô tả:** Tetrahedral `textureLoad`, shaper 1D, upload nền, giữ LUT cũ tới khi upload xong.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-006 (parity GPU vs CPU ≤ 1e-5/kênh và MT-1)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-09 — Thư viện LUT (`.lutbin`, index.json, id blake3, ghi nguyên tử)
- **Refs:** REQ-P08-13, AC-P08-09, plan §2.9
- **Depends:** T-P08-02, T-P08-04
- **Files:** `crates/literaw-io/src/lut/lutbin.rs`, `crates/literaw-core/src/library/luts.rs`, tests
- **Mô tả:** Chuẩn hóa (resample >65), khử trùng lặp, xóa, index; dọn tệp tạm khi khởi động.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRF-002 (cùng nội dung ⇒ cùng id; kill giữa chừng ⇒ không hỏng)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-10 — LUT thiếu: passthrough + `dev://degraded{reason:"lut_missing"}`
- **Refs:** REQ-P08-12, AC-P08-08
- **Depends:** T-P08-08, T-P08-09
- **Files:** `crates/literaw-core/src/nodes/look/resolve.rs`, `src-tauri/src/events.rs` (reason mới), tests
- **Mô tả:** Phân giải `lut_id`/`film_sim` qua thư viện; thiếu ⇒ bỏ phần đó, event 1 lần/session/id (chờ Q-P08-04).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PRF-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-11 — Hald CLUT nhập (PNG/TIFF 8/16-bit)
- **Refs:** REQ-P08-03, AC-P08-02, plan §2.4
- **Depends:** T-P08-02
- **Files:** `crates/literaw-io/src/lut/hald.rs`, tests
- **Mô tả:** Kiểm tra S = L³, dựng LUT N = L²; dùng decoder ảnh đã có (không thêm dependency).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-12 — IPC `look_import_lut[_bytes]`, `look_list`, `look_remove`, `look_export_cube`
- **Refs:** REQ-P08-13, spec §7, FR-127
- **Depends:** T-P08-09, T-F04-04
- **Files:** `src-tauri/src/commands/look.rs`, bindings tauri-specta, tests
- **Mô tả:** Lệnh chạy nền (job), lỗi `E_INVALID_ARG{path:"lut"|"hald"}`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PRF-002 (qua IPC)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-13 — Golden skin (G3 × SYN-LOOK) + golden LUT-SET (G7)
- **Refs:** REQ-P08-10, REQ-P08-15, AC-P08-07, AC-P08-10
- **Depends:** T-P08-08, T-P08-10
- **Files:** `crates/literaw-golden/tests/look.rs`, `tests/golden/look/` (baseline, duyệt Imaging), `tools/ref/colour_lut.py` (dev-only)
- **Mô tả:** Sinh SYN-LOOK teal-orange tổng hợp; đo Δh trong mục tiêu DEC-037(1); so colour-science.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-PRF-001, TC-GOLD-PRF-002, TC-INT-PIPE-019
- **DoD:** DoD chung + test "Test trước" xanh; baseline được Imaging ký.
- **Trạng thái:** Todo

## T-P08-14 — Bench N13 + nhập + upload
- **Refs:** REQ-P08-17, AC-P08-11
- **Depends:** T-P08-13
- **Files:** `crates/literaw-gpu/benches/look.rs`, `crates/literaw-io/benches/cube.rs`
- **Mô tả:** criterion theo §5 spec; ngưỡng hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-PRF-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-16 — N13 `skin_protect_scope = color_stack`: công thức, cache key, golden da (CHG-007; T-P08-CHG7-01)
- **Refs:** REQ-P08-10, REQ-P08-30, AC-P08-12, plan §2.7, §2.11
- **Depends:** T-P08-07, T-P08-08, T-P08-13, T-P02-CHG7-01
- **Files:** `crates/literaw-core/src/nodes/look/mod.rs`, `crates/literaw-gpu/shaders/color/look.wgsl`, `crates/literaw-golden/tests/look.rs`
- **Mô tả:** Đọc `look.skin_protect_scope`; `color_stack` trộn về đầu vào N11 (x₁₃ + (x₁₁ − x₁₃)·k·w(x₁₁)); cache key thêm scope; dirty từ N11; golden da Δh ≤ 8°.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** AC-P08-12 (TC-GOLD-PRF-001 mở rộng), TC-UNIT-PIPE (cache key N13)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P08-15 — i18n key mới + CHG đề xuất (skin band P05, LUT native 65, lut_missing event)
- **Refs:** spec §6, §9, DEC-037
- **Depends:** T-P08-01, T-P08-02, T-P08-03, T-P08-04, T-P08-05, T-P08-06, T-P08-07, T-P08-08, T-P08-09, T-P08-10, T-P08-11, T-P08-12, T-P08-13, T-P08-14, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `specs/changes/` (bản nháp CHG, không tự duyệt)
- **Mô tả:** Thêm key `edit.profile.{film_sim, lut_import, lut_remove, lut_input_space, lut_missing}`, `common.error.{lut_invalid, hald_invalid}` + tooltip; soạn CHG cho Q-P08-01/04/07; chờ duyệt.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` xanh
- **DoD:** DoD chung; CHG được người duyệt ghi nhận.
- **Trạng thái:** Todo
