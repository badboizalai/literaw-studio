---
id: TASKS-P10
spec: SPEC-P10
status: Draft
---
# Tasks — SPEC-P10 Optics & Geometry (N02, N17)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `GeomConsts`; **không đọc/chép mã lensfun (LGPL), RapidRAW (AGPL), darktable/RawTherapee (GPL)** — PR có mục **"Nguồn tham khảo"** (spec này + tài liệu công khai lensfun, đặc tả EXIF/TIFF Orientation); DB lensfun chỉ là dữ liệu tách rời; không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

**Routing (SDD §7.2):** Opus = toán hình học/số học, spike, review; Sonnet = cài đặt CPU/GPU/IPC; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 04, 05, 07}`; `02 → 03`; `05 → 06`; `{03, 04, 07} → 08`; `08 → {09, 11}`; `07 → 10`; `11 → 12`; `{06, 12} → 13`; `{06, 10, 12} → 14`; `{09, 12, 13} → 15`; `15 → 16`; tất cả → 17. Liên spec: **T-P10-08 → T-P07-10** (TAT), **T-P10-08 → T-P05 eyedropper** (thay stub), **T-P10-08 → T-P11-11** (`source_bbox`), **T-P10-08 → M01/M03** (khung O).

## T-P10-01 — Contracts: kiểu optics/geometry, struct GPU, schema IPC, khung crate
- **Refs:** `contracts/geom_types.rs`, `contracts/geom_uniforms.wgsl`, `contracts/geom_ipc.schema.json`
- **Depends:** T-P02-01, T-F04-04
- **Files:** `crates/literaw-optics/` (khung, Q-P10-08), `crates/literaw-core/src/geom/mod.rs`, `crates/literaw-gpu/shaders/geom/*.wgsl` (struct), `crates/literaw-gpu/tests/geom_layout.rs`
- **Mô tả:** Kiểu theo contract; 48 B / 192 B khớp WGSL; schema IPC sinh qua gen-contracts; `cargo deny check` cho quick-xml (đã trong BOM).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-006 (size_of + offset naga reflect; schema = contract)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-02 — D4 `Orientation` (EXIF 1–8, rotate, flip, hợp/nghịch)
- **Refs:** REQ-P10-08, AC-P10-06, plan §2.7
- **Depends:** T-P10-01
- **Files:** `crates/literaw-core/src/geom/orientation.rs`, tests
- **Mô tả:** Bảng EXIF → ma trận, compose/inverse/det; render CPU ảnh mũi tên.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-001 (64 tổ hợp; tính chất nhóm)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-03 — Crop: `output_size`, `rotate_crop`, IPC `geom_rotate`
- **Refs:** REQ-P10-09, REQ-P10-11, REQ-P10-12, AC-P10-06, AC-P10-07
- **Depends:** T-P10-02
- **Files:** `crates/literaw-core/src/geom/crop.rs`, `src-tauri/src/commands/geom.rs` (geom_rotate), tests
- **Mô tả:** Tỉ lệ chính xác (a·k, b·k); xoay/lật biến đổi crop + θ trong một patch.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-001 (phần crop giữ nội dung), TC-UNIT-GEO-002 (phần tỉ lệ)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-04 — Phối cảnh: dựng H, H⁻¹ (f64), kiểm hợp lệ
- **Refs:** REQ-P10-10, plan §2.8
- **Depends:** T-P10-01
- **Files:** `crates/literaw-core/src/geom/frames.rs`, tests
- **Mô tả:** K từ focal35 (mặc định 28 mm), R_x/R_y/R_z, S_σ, chuẩn hóa; cờ tính năng `geom.perspective`.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-002 (đường dọc hội tụ được làm song song với v phù hợp; H·H⁻¹ = I ≤ 1e-9)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-05 — Parser DB lensfun XML (quick-xml, không DTD/entity) + fuzz
- **Refs:** REQ-P10-01, AC-P10-01, NFR-032
- **Depends:** T-P10-01
- **Files:** `crates/literaw-optics/src/db.rs`, `fuzz/fuzz_targets/lensdb_parse.rs`, tests
- **Mô tả:** Đọc camera/lens/calibration; loại hệ số NaN/Inf; giới hạn 8 MiB/tệp; thư mục dữ liệu + người dùng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-06 — Matcher EXIF → profile (điểm, ngưỡng, hòa)
- **Refs:** REQ-P10-02, plan §2.3
- **Depends:** T-P10-05
- **Files:** `crates/literaw-optics/src/matcher.rs`, tests
- **Mô tả:** Chuẩn hóa chuỗi, bí danh maker, điểm, LensMatch; IPC `lens_list_profiles`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-OPT-001 (phần đơn vị trên bảng EXIF tổng hợp 200 dòng)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-07 — Mô hình distortion/TCA/vignette + nội suy + chuẩn hóa bán kính
- **Refs:** REQ-P10-03, REQ-P10-04, REQ-P10-05, AC-P10-03, plan §2.2, §2.4
- **Depends:** T-P10-01
- **Files:** `crates/literaw-optics/src/{models.rs, interp.rs}`, `tools/ref/lens_models.py` (dev-only), tests
- **Mô tả:** eval/deriv, lerp theo focal, lưới vignette; `s_auto` (tìm nhị phân); R_n theo kết quả S-P10-1.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-08 — `GeomMap` V↔S (frames, Newton, TCA kênh), `source_bbox`, IPC `geom_map_view_to_source`/`geom_map_source_to_view`
- **Refs:** REQ-P10-15, REQ-P10-16, AC-P10-09, plan §2.2, §2.10
- **Depends:** T-P10-03, T-P10-04, T-P10-07
- **Files:** `crates/literaw-core/src/geom/map.rs`, `src-tauri/src/commands/geom.rs` (map), tests
- **Mô tả:** Ánh xạ tổng hợp, nghịch Newton, oriented↔source cho mask/AI, bbox cho P11; thay stub identity của P05/P07.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-004 (round-trip < 0,01 px; bbox chứa vết đọc; 1 000 điểm ≤ 1 ms)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-09 — `fit_crop` + công cụ đường kẻ straighten + IPC `geom_fit_crop`
- **Refs:** REQ-P10-13, REQ-P10-18, AC-P10-08, AC-P10-10, plan §2.9
- **Depends:** T-P10-08
- **Files:** `crates/literaw-core/src/geom/crop.rs` (fit), `src-tauri/src/commands/geom.rs`, tests
- **Mô tả:** Tìm nhị phân co + dịch tâm; `straighten_from_line`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-003, TC-UNIT-GEO-005
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-10 — N02 vignette (CPU + WGSL trên CFA)
- **Refs:** REQ-P10-07, AC-P10-05, plan §2.6
- **Depends:** T-P10-07
- **Files:** `crates/literaw-core/src/nodes/lens_vignette.rs`, `crates/literaw-gpu/shaders/geom/vignette.wgsl`, tests
- **Mô tả:** Gain theo r, kẹp; v = 0 ⇒ skipped.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-003
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-11 — N17 CPU: warp tổng hợp, bilinear/Lanczos-3 thích nghi, kẹp biên + cờ
- **Refs:** REQ-P10-14, REQ-P10-17, AC-P10-07, plan §2.11
- **Depends:** T-P10-08
- **Files:** `crates/literaw-core/src/nodes/geometry.rs`, tests
- **Mô tả:** Tham chiếu CPU; Jacobian cục bộ; 3 điểm lấy mẫu khi TCA; `outOfBounds` trong render-state.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-002 (SYN-GRID < 0,3 px)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-12 — N17 WGSL + parity + tile
- **Refs:** REQ-P10-17, REQ-P10-20, AC-P10-11
- **Depends:** T-P10-11
- **Files:** `crates/literaw-gpu/shaders/geom/warp.wgsl`, `crates/literaw-gpu/src/nodes/geometry.rs`
- **Mô tả:** `textureLoad` nội suy tay (CPU ≡ GPU); tile theo `source_bbox`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-GEO-001, TC-INT-PIPE-009
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-13 — TCA tự động (NCC gradient, cache) — CHG-005 đã áp, mở khoá
- **Refs:** REQ-P10-05, REQ-P10-06, AC-P10-04, plan §2.5
- **Depends:** T-P10-06, T-P10-12
- **Files:** `crates/literaw-optics/src/autoca.rs`, tests
- **Mô tả:** Tìm thô/tinh k_R, k_B trên L1; ưu tiên profile.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-14 — LENS-SET tích hợp (khớp ≥ 80 %, sai ≤ 2 %)
- **Refs:** REQ-P10-02, AC-P10-02
- **Depends:** T-P10-06, T-P10-10, T-P10-12
- **Files:** `crates/literaw-optics/tests/lens_set.rs`, `tests/data/lens_set.csv` (nhãn; RAW qua git-lfs theo 07_TEST_DATA)
- **Mô tả:** Chạy bộ test 7 nhóm DEC-022; báo cáo tỉ lệ.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-INT-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-15 — Golden SYN-GRID/SYN-CA + preview vs export
- **Refs:** REQ-P10-06, REQ-P10-17, AC-P10-04, AC-P10-07
- **Depends:** T-P10-09, T-P10-12, T-P10-13
- **Files:** `crates/literaw-golden/tests/geometry.rs`, `tests/golden/geometry/` (baseline, duyệt Imaging)
- **Mô tả:** Sai số điểm lưới, SSIM preview/export, viền TCA.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-GEO-001, TC-GOLD-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh; baseline Imaging ký.
- **Trạng thái:** Todo

## T-P10-16 — Bench N02/N17/DB/matcher
- **Refs:** REQ-P10-19, AC-P10-12
- **Depends:** T-P10-15
- **Files:** `crates/literaw-gpu/benches/geometry.rs`, `crates/literaw-optics/benches/db.rs`
- **Mô tả:** criterion theo §5; ngưỡng hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-GEO-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Todo

## T-P10-17 — i18n, ghi công DB, CHG đề xuất (perspective.aspect, defringe), spike S-P10-1
- **Refs:** spec §6, §9, 01_OSS §16
- **Depends:** T-P10-01, T-P10-02, T-P10-03, T-P10-04, T-P10-05, T-P10-06, T-P10-07, T-P10-08, T-P10-09, T-P10-10, T-P10-11, T-P10-12, T-P10-13, T-P10-14, T-P10-15, T-P10-16, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `resources/lensfun-db/ATTRIBUTION.md`, `specs/changes/` (bản nháp CHG)
- **Mô tả:** Key `edit.crop.{perspective_*, constrain, straighten_tool}`, `edit.optics.{profile_none, profile_manual, db_attribution, ca_auto}` + tooltip; tệp ghi công CC-BY-SA (Legal duyệt); CHG cho Q-P10-04/06 (Q-P10-02 đã đóng bởi CHG-005).
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` xanh
- **DoD:** DoD chung; Legal ký ghi công; CHG gửi duyệt.
- **Trạng thái:** Todo
