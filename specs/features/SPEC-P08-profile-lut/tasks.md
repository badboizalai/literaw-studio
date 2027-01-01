---
id: TASKS-P08
spec: SPEC-P08
status: Active
---
# Tasks — SPEC-P08 Look/Profile LUT (N13)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `LutLimits`/`SkinBandConsts`; không đọc/chép mã GPL (RawTherapee, darktable, G'MIC) hay LUT bên thứ ba — PR có mục **"Nguồn tham khảo"** (spec này + Adobe Cube LUT Spec 1.0, Kasson et al. 1995); không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

**Routing (SDD §7.2):** Opus = toán/thiết kế số học, spike, review; Sonnet = cài đặt CPU/GPU/IPC; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 04, 05, 06}`; `02 → 11`; `{02, 11} → 03`; `{02, 04} → 09`; `{04, 05, 06} → 07 → 08`; `{08, 09} → 10`; `{09, 11} → 12`; `{08, 10} → 13 → 14`; `{07, 08, 13} → 16`; tất cả → 15. Liên spec: **T-P02-01, T-F04-04 → T-P08-01**; **T-P04-05, T-P06-02 → T-P08-05**; **T-P06-02, T-P04-01 → T-P08-06**; **T-P04-07 → T-P08-08**; **T-F04-05 → T-P08-10**; **T-P02-24 → T-P08-16**; **T-P08-05 → SPEC-P05 (skin band, CHG tiếp theo)**; **T-P08-12 → SPEC-L01** (preset kèm LUT).

## T-P08-01 — Contracts: kiểu LUT, `LookParamsGpu`, `LutRecord`, khung module + test layout
- **Refs:** `contracts/lut_types.rs`, `contracts/look_uniforms.wgsl`, `contracts/lut_record.schema.json`
- **Depends:** T-P02-01, T-F04-04
- **Files:** `crates/literaw-color/src/lut.rs` (kiểu), `crates/literaw-io/src/lut/mod.rs`, `crates/literaw-gpu/shaders/color/look.wgsl` (struct), `crates/literaw-gpu/tests/look_layout.rs`
- **Mô tả:** Tạo kiểu theo contract; `LookParamsGpu` 64 B khớp WGSL; schema `LutRecord` sinh qua gen-contracts.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-007 (size_of = 64; offset naga reflect; schema sinh = contract)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #115)

## T-P08-02 — Parser + writer `.cube` (1D/3D/shaper, DOMAIN, INPUT_RANGE)
- **Refs:** REQ-P08-01, REQ-P08-02, REQ-P08-14, AC-P08-01, plan §2.3, §2.10
- **Depends:** T-P08-01
- **Files:** `crates/literaw-io/src/lut/cube.rs`, `crates/literaw-io/tests/cube.rs`, `tests/data/cube/` (tệp tổng hợp tự sinh)
- **Mô tả:** Parser theo dòng có giới hạn, lỗi `LutErrorReason`, writer shortest round-trip. Sinh CUBE-SET bằng script trong test (không tải LUT bên ngoài).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001 (40 tệp hỏng → đúng reason/line; round-trip 100 LUT)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #125)

## T-P08-03 — Fuzz `cube_parse`, `hald_parse`
- **Refs:** REQ-P08-02, REQ-P08-03, NFR-032, IMP-SEC-003
- **Depends:** T-P08-02, T-P08-11
- **Files:** `fuzz/fuzz_targets/cube_parse.rs`, `fuzz/fuzz_targets/hald_parse.rs`, `.github/workflows/fuzz.yml` (thêm target)
- **Mô tả:** cargo-fuzz, corpus từ CUBE-SET; giới hạn RSS 512 MB; nightly 1 h.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-PRF-001 (chạy fuzz 10 phút trong PR, không crash/OOM)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** In progress — `cube_parse` xong (fuzz 571 s, 0 crash); `hald_parse` chờ T-P08-11 (Todo)

## T-P08-04 — Tetrahedral + 1D + resample (CPU)
- **Refs:** REQ-P08-04, REQ-P08-05, AC-P08-03, plan §2.5
- **Depends:** T-P08-01
- **Files:** `crates/literaw-color/src/lut.rs`, `crates/literaw-color/tests/lut_tetra.rs`
- **Mô tả:** `tetra`, `lerp1d`, `resample` theo plan; phá hòa cố định; proptest affine-exact.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-018, TC-UNIT-PRF-003 (đồng nhất N ∈ {2,17,33,65,129} ≤ 1e-6; affine ≤ 1e-6; resample ≤ 1e-3)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #157)

## T-P08-05 — `skin::protect_weight` (DEC-037) CPU + WGSL dùng chung
- **Refs:** REQ-P08-09, AC-P08-06, DEC-037, DEC-058, plan §2.7
- **Depends:** T-P08-01, T-P04-05, T-P06-02
- **Files:** `crates/literaw-color/src/skin.rs`, `crates/literaw-gpu/shaders/color/skin.wgsl`, `crates/literaw-color/tests/skin_protect.rs`
- **Mô tả:** Chuẩn hóa Y = 0,18, Bradford D50 (tái dùng `literaw_color::{cat, measure}`), Lab D50, raised-cosine bất đối xứng, cổng C*/L_p (`perceptual_luma` P06), × mask. Hợp nhất `SkinBand` v1 của SPEC-P05 theo DEC-058 sẽ đi qua CHG riêng sau `IMP-COL-008` (T-P08-15).
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-006 (w(48°,20,0,5)=1; 0 ngoài dải; liên tục; bất biến phơi sáng; CPU vs WGSL ≤ 1e-5)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #172)

## T-P08-06 — Mã hóa/giải mã input_space (display_srgb, rec709_g24, scene_log)
- **Refs:** REQ-P08-06, REQ-P08-07, REQ-P08-16, AC-P08-04, plan §2.6
- **Depends:** T-P08-01, T-P06-02, T-P04-01
- **Files:** `crates/literaw-core/src/nodes/look/encode.rs`, `crates/literaw-core/tests/look_encode.rs`
- **Mô tả:** Dùng bước tuyến tính DRT v1 của `curvespace` (P06, tránh OETF hai lần) + ma trận 2020↔709 (P04); ρ, δ đi vòng; NaN → 0.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-004 (đồng nhất ≤ 1e-4 tương đối trên lưới 33³ + laser Rec.2020; LUT đảo R↔B)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #186)

## T-P08-07 — N13 CPU: `LookResolved::apply` (chuỗi, Amount, skin)
- **Refs:** REQ-P08-08, REQ-P08-10, REQ-P08-11, AC-P08-05, plan §2.7, §2.8
- **Depends:** T-P08-04, T-P08-05, T-P08-06
- **Files:** `crates/literaw-core/src/nodes/look/mod.rs`, `crates/literaw-core/tests/look_apply.rs`
- **Mô tả:** Node N13 CPU; `is_identity` ⇒ skipped; chuỗi film_sim → lut.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-005 (amount 0/50/100/200; chuỗi = tuần tự ± 1e-6)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #239)

## T-P08-08 — WGSL `look.wgsl` + gộp Mega-Pass + LUT texture cache (LRU 4)
- **Refs:** REQ-P08-05, REQ-P08-15, REQ-P08-17, plan §2.11
- **Depends:** T-P08-07, T-P04-07
- **Files:** `crates/literaw-gpu/shaders/color/look.wgsl`, `crates/literaw-gpu/src/lut_cache.rs`, `crates/literaw-gpu/src/megapass.rs` (đoạn N13)
- **Mô tả:** Tetrahedral `textureLoad`, shaper 1D, upload nền, giữ LUT cũ tới khi upload xong.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-006 (parity GPU vs CPU ≤ 1e-5/kênh và MT-1)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #353)

## T-P08-09 — Thư viện LUT (`.lutbin`, index.json, id blake3, ghi nguyên tử)
- **Refs:** REQ-P08-13, AC-P08-09, plan §2.9
- **Depends:** T-P08-02, T-P08-04
- **Files:** `crates/literaw-io/src/lut/lutbin.rs`, `crates/literaw-core/src/library/luts.rs`, `crates/literaw-core/tests/lut_library.rs`
- **Mô tả:** Chuẩn hóa (resample >65), khử trùng lặp, xóa, index; dọn tệp tạm khi khởi động.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRF-002 (cùng nội dung ⇒ cùng id; kill giữa chừng ⇒ không hỏng)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #178)

## T-P08-10 — LUT thiếu: passthrough + `dev://degraded{reason:"lut_missing"}`
- **Refs:** REQ-P08-12, AC-P08-08, DEC-028
- **Depends:** T-P08-08, T-P08-09, T-F04-05
- **Files:** `crates/literaw-core/src/nodes/look/resolve.rs`, `crates/literaw-app/src/ipc/events.rs` (thêm `DegradeReason::LutMissing` + `path?: Option<String>` sau CHG SPEC-F04), `crates/literaw-core/tests/look_resolve.rs`
- **Mô tả:** Phân giải `lut_id`/`film_sim` qua thư viện; thiếu ⇒ bỏ phần đó, phát `dev://degraded{sessionId, reason:"lut_missing", path}` (`path` = JSON Pointer `"/look/lut_id"` hoặc `"/look/film_sim"`) 1 lần/session/id (Q-P08-04 đã chốt; mở rộng `events.rs` qua CHG F04 trước khi sửa).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PRF-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (CHG-0048, CHG-0062) — `LutMissingGate` chưa có caller; sẽ nối cùng đường render N13.

## T-P08-11 — Hald CLUT nhập (PNG/TIFF 8/16-bit)
- **Refs:** REQ-P08-03, AC-P08-02, plan §2.4
- **Depends:** T-P08-02
- **Files:** `crates/literaw-io/src/lut/hald.rs`, `crates/literaw-io/tests/hald.rs`
- **Mô tả:** Kiểm tra S = L³, dựng LUT N = L²; dùng decoder ảnh đã có (không thêm dependency).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PRF-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #689)

## T-P08-12 — IPC `look_import_lut[_bytes]`, `look_list`, `look_remove`, `look_export_cube`
- **Refs:** REQ-P08-13, spec §7, FR-127, DEC-154, DEC-162
- **Depends:** T-P08-09, T-P08-11, T-F04-04
- **Files:** `crates/literaw-app/src/ipc/look.rs`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/tests/look_ipc.rs`, bindings tauri-specta (`gen-contracts`)
- **Mô tả:** Lệnh async chạy trên worker thread (`spawn_blocking`, không chặn UI — Hiến chương 3.4; ≤ 200 ms nên không thêm `JobKind` mới vào F04), đặt `pub` trong `ipc::commands` không dùng `#[specta::specta]` (DEC-162); `look_import_lut_bytes` nhận bytes thô (không base64, REQ-F04-12); lỗi `E_INVALID_ARG{path:"lut"|"hald", reason, line?}`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PRF-002 (qua IPC)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** In Progress — cube/list/remove/export xong; nhánh Hald (`path:"hald"`) chờ T-P08-11 (Todo).

## T-P08-13 — Golden skin (G3 × SYN-LOOK) + golden LUT-SET (G7)
- **Refs:** REQ-P08-10, REQ-P08-15, AC-P08-07, AC-P08-10
- **Depends:** T-P08-08, T-P08-10
- **Files:** `crates/literaw-golden/tests/look.rs`, `tests/golden/look/` (baseline, duyệt Imaging), `tools/ref/colour_lut.py` (dev-only)
- **Mô tả:** Sinh SYN-LOOK teal-orange tổng hợp; đo Δh trong mục tiêu DEC-037(1); so colour-science.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-PRF-001, TC-GOLD-PRF-002, TC-INT-PIPE-019
- **DoD:** DoD chung + test "Test trước" xanh; baseline được Imaging ký.
- **Trạng thái:** In Progress (PR #388) — TC xanh trên dữ liệu tổng hợp (golden ở `literaw-testkit`, `testdata/golden/look/`, theo CHG-0028); chờ Imaging ký baseline, tham chiếu colour-science, bộ G3/G7 thật.

## T-P08-14 — Bench N13 + nhập + upload
- **Refs:** REQ-P08-17, AC-P08-11
- **Depends:** T-P08-13
- **Files:** `crates/literaw-gpu/benches/look.rs`, `crates/literaw-io/benches/cube.rs`
- **Mô tả:** criterion theo §5 spec; ngưỡng hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-PRF-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #412)

## T-P08-16 — N13 `skin_protect_scope = color_stack`: công thức, cache key, golden da (CHG-007)
- **Refs:** REQ-P08-10, REQ-P08-30, AC-P08-12, plan §2.7, §2.11
- **Depends:** T-P08-07, T-P08-08, T-P08-13, T-P02-24
- **Files:** `crates/literaw-core/src/nodes/look/mod.rs`, `crates/literaw-gpu/shaders/color/look.wgsl`, `crates/literaw-core/tests/look_apply.rs`, `crates/literaw-golden/tests/look.rs`
- **Mô tả:** Đọc `look.skin_protect_scope` (`literaw_core::params::SkinProtectScope`); `color_stack` trộn về đầu vào N11 (x₁₃ + (x₁₁ − x₁₃)·k·w(x₁₁)); cache key thêm scope; dirty từ N11; golden da Δh ≤ 8°.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-008, TC-UNIT-PRF-008 (cache key N13 + dirty N11 + `color_stack` blend), TC-GOLD-PRF-001 (mở rộng `color_stack`)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #404)

## T-P08-15 — i18n key mới + CHG đồng bộ tài liệu & phụ thuộc (F04 `lut_missing`, P05 skin band, 03_COLOR/IMP-COL-004/05_API)
- **Refs:** spec §6, §9, DEC-037, DEC-058, DEC-060, DEC-096
- **Depends:** T-P08-01, T-P08-02, T-P08-03, T-P08-04, T-P08-05, T-P08-06, T-P08-07, T-P08-08, T-P08-09, T-P08-10, T-P08-11, T-P08-12, T-P08-13, T-P08-14, T-P08-16, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `specs/changes/` (bản nháp CHG tiếp theo, không tự duyệt)
- **Mô tả:** Thêm key `edit.profile.{film_sim, lut_import, lut_remove, lut_input_space, lut_missing}`, `edit.hsl.skin_protect_scope`, `common.error.{lut_invalid, hald_invalid}` + tooltip (cập nhật `edit.hsl.skin_protect` bỏ tên nền tảng theo DEC-096 và ghi rõ phạm vi `skin_protect_scope`); soạn bản nháp CHG đồng bộ `03_COLOR_SCIENCE` §4 / `IMP-COL-004` (DEC-060), `05_API_CONTRACTS.md` §8 (`look_*`), và CHG hợp nhất `SkinBand` P05 → `protect_weight` (DEC-058) sau `IMP-COL-008`; chờ duyệt.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` xanh
- **DoD:** DoD chung; CHG được người duyệt ghi nhận.
- **Trạng thái:** Done

## T-P08-17 — Resolve film sim và LUT nhập trong N13
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), AC-P08-08, REQ-P08-12, contracts/lut_types.rs
- **Depends:** T-P05-34, T-P08-07, T-P08-08, T-P08-09, T-P08-10, T-P08-12, T-P08-16
- **Files:** `crates/literaw-core/src/{graph/develop.rs,library/luts.rs,nodes/look/**}`, `crates/literaw-app/src/ipc/{commands,events,look}.rs`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Gắn loader cục bộ dựa trên LutLibrary cho cả hai đường; dùng đúng input space, thứ tự film sim → LUT nhập, amount/skin protect trên cả stack. Tính khóa từ tài nguyên đã resolve và dữ liệu bảo vệ da nếu có. Có thể dùng N13 CPU đầy đủ khi GPU chưa gắn texture LUT. Dùng LutMissingGate và passthrough từng ID thiếu theo hợp đồng, giữ nguyên snapshot. Dùng các bản ghi dựng sẵn hiện có; cung cấp fixture theo hợp đồng cho film sim.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** AC-P08-08, TC-UNIT-PRF-004 và TC-INT-PIPE-010 qua executor preview + export. Nạp LUT .cube qua kho app, kiểm film sim fixture và LUT riêng rồi ghép hai LUT có thứ tự khác nhau, sau grading và trước mask. So đầu ra mỗi ca với export; kiểm amount=0, color-stack skin protect, ID mất và một sự kiện đúng JSON Pointer trong phiên. Xuất lại bằng snapshot sidecar sau khi đóng phiên.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #686)
