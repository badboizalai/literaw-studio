---
id: TASKS-P10
spec: SPEC-P10
status: Active
---
# Tasks — SPEC-P10 Optics & Geometry (N02, N17)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `GeomConsts`; **không đọc/chép mã lensfun (LGPL), RapidRAW (AGPL), darktable/RawTherapee (GPL)** — PR có mục **"Nguồn tham khảo"** (spec này + tài liệu công khai lensfun, đặc tả EXIF/TIFF Orientation); DB lensfun chỉ là dữ liệu tách rời; không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

**Routing (SDD §7.2):** Opus = toán hình học/số học, spike, review; Sonnet = cài đặt CPU/GPU/IPC; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 04, 05, 18}`; `02 → 03`; `05 → 06`; `{01, 18} → 07`; `{03, 04, 07} → 08`; `08 → {09, 11}`; `07 → 10`; `11 → 12`; `{06, 12} → 13`; `{06, 10, 12} → 14`; `{09, 12, 13} → 15`; `15 → 16`; tất cả → 17. Liên spec: **T-P10-08 → T-P07-10** (TAT), **T-P10-08 → T-P05 eyedropper** (thay stub), **T-P10-08 → T-P11-11** (`source_bbox`), **T-P10-08 → M01/M03** (khung O).

## T-P10-01 — Contracts: kiểu optics/geometry, struct GPU, schema IPC, khung module
- **Refs:** `contracts/geom_types.rs`, `contracts/geom_uniforms.wgsl`, `contracts/geom_ipc.schema.json`
- **Depends:** T-P02-01, T-F04-04
- **Files:** `crates/literaw-core/src/optics/mod.rs`, `crates/literaw-core/src/geom/mod.rs`, `crates/literaw-core/tests/geom_layout.rs`, `crates/literaw-gpu/shaders/geom/*.wgsl` (struct), `crates/literaw-app/src/ipc/geom.rs`, `crates/literaw-app/src/ipc/commands.rs`
- **Mô tả:** Kiểu theo contract trong `literaw-core::optics` & `literaw-core::geom` (chốt Q-P10-08); 48 B / 192 B khớp WGSL; kiểu IPC (`specta::Type`, không `u64`/`i64` theo DEC-162) và schema IPC sinh qua gen-contracts; `cargo deny check` cho `quick-xml` (MIT, đã trong BOM).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-006 (size_of + offset naga reflect; schema = contract)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #121; `WarpParams.filter` đổi thành `filter_mode` vì `filter` là từ khóa WGSL; cần CHG; `geom_ipc.schema.json` chưa sinh do chưa có command P10; `quick-xml` chưa thêm vì chưa có code dùng)

## T-P10-02 — D4 `Orientation` (EXIF 1–8, rotate, flip, hợp/nghịch)
- **Refs:** REQ-P10-08, AC-P10-06, plan §2.7
- **Depends:** T-P10-01
- **Files:** `crates/literaw-core/src/geom/orientation.rs`, tests
- **Mô tả:** Bảng EXIF → ma trận, compose/inverse/det; render CPU ảnh mũi tên.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-001 (64 tổ hợp; tính chất nhóm)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #132)

## T-P10-03 — Crop: `output_size`, `rotate_crop`, IPC `geom_rotate`
- **Refs:** REQ-P10-09, REQ-P10-11, REQ-P10-12, AC-P10-06, AC-P10-07
- **Depends:** T-P10-02
- **Files:** `crates/literaw-core/src/geom/crop.rs`, `crates/literaw-app/src/ipc/geom.rs`, `crates/literaw-app/src/ipc/commands.rs`, tests
- **Mô tả:** Tỉ lệ chính xác (a·k, b·k); xoay/lật biến đổi crop + θ trong một patch nguyên tử (trả `ParamsVersion`, 1 bước undo P13).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-001 (phần crop giữ nội dung), TC-UNIT-GEO-002 (phần tỉ lệ)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #136)

## T-P10-04 — Phối cảnh: dựng H, H⁻¹ (f64), kiểm hợp lệ
- **Refs:** REQ-P10-10, plan §2.8
- **Depends:** T-P10-01
- **Files:** `crates/literaw-core/src/geom/frames.rs`, tests
- **Mô tả:** K từ focal35 (mặc định 28 mm), R_x/R_y/R_z, S_σ, chuẩn hóa; cờ tính năng `geom.perspective`.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-002 (đường dọc hội tụ được làm song song với v phù hợp; H·H⁻¹ = I ≤ 1e-9)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #137)

## T-P10-05 — Parser DB lensfun XML (quick-xml, không DTD/entity) + fuzz
- **Refs:** REQ-P10-01, AC-P10-01, NFR-032
- **Depends:** T-P10-01
- **Files:** `crates/literaw-core/src/optics/db.rs`, `crates/literaw-core/Cargo.toml`, `fuzz/fuzz_targets/lensdb_parse.rs`, tests
- **Mô tả:** Đọc camera/lens/calibration; loại hệ số NaN/Inf; giới hạn 8 MiB/tệp; thư mục dữ liệu + người dùng qua `AppPaths` (DEC-132).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #140)

## T-P10-06 — Matcher EXIF → profile (điểm, ngưỡng, hòa)
- **Refs:** REQ-P10-02, plan §2.3
- **Depends:** T-P10-05
- **Files:** `crates/literaw-core/src/optics/matcher.rs`, `crates/literaw-app/src/ipc/geom.rs`, `crates/literaw-app/src/ipc/commands.rs`, tests
- **Mô tả:** Chuẩn hóa chuỗi, bí danh maker, điểm, `LensMatch`; IPC `lens_list_profiles`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-OPT-001 (phần đơn vị trên bảng EXIF tổng hợp 200 dòng)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #142)

## T-P10-07 — Mô hình distortion/TCA/vignette + nội suy + chuẩn hóa bán kính
- **Refs:** REQ-P10-03, REQ-P10-04, REQ-P10-05, AC-P10-03, plan §2.2, §2.4
- **Depends:** T-P10-01, T-P10-18
- **Files:** `crates/literaw-core/src/optics/{models.rs, interp.rs}`, `tools/ref/lens_models.py` (dev-only), tests
- **Mô tả:** eval/deriv, lerp theo focal, lưới vignette; `s_auto` (tìm nhị phân); `R_n`/`R_n_vig` theo công thức Q-P10-01 đã xác minh tại `T-P10-18` (S-P10-1).
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #177; R_n/R_n_vig theo Q-P10-01, xác minh ảnh thật V-P10-Q01 còn chờ T-P10-18; hằng s_auto 256/30 cục bộ trong interp.rs, chưa vào GeomConsts)

## T-P10-08 — `GeomMap` V↔S (frames, Newton, TCA kênh), `source_bbox`, IPC `geom_map_view_to_source`/`geom_map_source_to_view`
- **Refs:** REQ-P10-15, REQ-P10-16, AC-P10-09, plan §2.2, §2.10
- **Depends:** T-P10-03, T-P10-04, T-P10-07
- **Files:** `crates/literaw-core/src/geom/map.rs`, `crates/literaw-app/src/ipc/geom.rs`, `crates/literaw-app/src/ipc/commands.rs`, tests
- **Mô tả:** Ánh xạ tổng hợp, nghịch Newton, oriented↔source cho mask/AI, bbox cho P11; thay stub identity của P05/P07.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-004 (round-trip < 0,01 px; bbox chứa vết đọc; 1 000 điểm ≤ 1 ms)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #184; IPC `geom_map_*` là hàm thuần, chưa đăng ký command vì chưa có kho phiên)

## T-P10-09 — `fit_crop` + công cụ đường kẻ straighten + IPC `geom_fit_crop`
- **Refs:** REQ-P10-13, REQ-P10-18, AC-P10-08, AC-P10-10, plan §2.9
- **Depends:** T-P10-08
- **Files:** `crates/literaw-core/src/geom/crop.rs` (fit + straighten), `crates/literaw-app/src/ipc/geom.rs`, `crates/literaw-app/src/ipc/commands.rs`, tests
- **Mô tả:** Tìm nhị phân co + dịch tâm; `straighten_from_line`; khi "Giới hạn trong ảnh" bật, gửi patch nguyên tử gộp tham số nguồn + `geometry.crop` cùng `coalesce_key` (1 bước undo P13, chốt Q-P10-07).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-003, TC-UNIT-GEO-005
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #237; `geom_fit_crop` là hàm thuần, chưa đăng ký command vì chưa có kho phiên; công cụ đường kẻ trên UI chưa có)

## T-P10-10 — N02 vignette (CPU + WGSL trên CFA)
- **Refs:** REQ-P10-07, AC-P10-05, plan §2.6
- **Depends:** T-P10-07
- **Files:** `crates/literaw-core/src/nodes/lens_vignette.rs`, `crates/literaw-gpu/shaders/geom/vignette.wgsl`, tests
- **Mô tả:** Gain theo r, kẹp; v = 0 ⇒ skipped.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-OPT-003
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (CPU `lens_vignette.rs` + `vignette.wgsl` parse/validate; parity GPU chưa dispatch)

## T-P10-11 — N17 CPU: warp tổng hợp, bilinear/Lanczos-3 thích nghi, kẹp biên + cờ
- **Refs:** REQ-P10-14, REQ-P10-17, AC-P10-07, plan §2.11
- **Depends:** T-P10-08
- **Files:** `crates/literaw-core/src/nodes/geometry.rs`, tests
- **Mô tả:** Tham chiếu CPU; Jacobian cục bộ; 3 điểm lấy mẫu khi TCA; `outOfBounds` trong render-state.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-002 (SYN-GRID < 0,3 px)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #215)

## T-P10-12 — N17 WGSL + parity + tile
- **Refs:** REQ-P10-17, REQ-P10-20, AC-P10-11
- **Depends:** T-P10-11
- **Files:** `crates/literaw-gpu/shaders/geom/warp.wgsl`, `crates/literaw-gpu/src/nodes/geometry.rs`, tests
- **Mô tả:** `textureLoad` nội suy tay (CPU ≡ GPU); tile theo `source_bbox`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-GEO-001, TC-INT-PIPE-009
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #255)

## T-P10-13 — TCA tự động (NCC gradient, cache) — CHG-005 đã áp, mở khoá
- **Refs:** REQ-P10-05, REQ-P10-06, AC-P10-04, plan §2.5
- **Depends:** T-P10-06, T-P10-12
- **Files:** `crates/literaw-core/src/optics/autoca.rs`, tests
- **Mô tả:** Tìm thô/tinh k_R, k_B trên L1; ưu tiên profile.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #294)

## T-P10-14 — LENS-SET tích hợp (khớp ≥ 80 %, sai ≤ 2 %)
- **Refs:** REQ-P10-02, AC-P10-02
- **Depends:** T-P10-06, T-P10-10, T-P10-12
- **Files:** `crates/literaw-core/tests/lens_set.rs`, `testdata/optics/lens_set.csv` (nhãn; RAW qua git-lfs theo 07_TEST_DATA)
- **Mô tả:** Chạy bộ test 7 nhóm DEC-022; báo cáo tỉ lệ.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-INT-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #365 + PR #393: LENS-SET 140 RAW CC0 / 7 nhóm, script tải, test `#[ignore]`, job nightly; AC-P10-02 đạt theo CHG-0061 Approved: có tên 82/84 = 97,6 %, chỉ có mã số 21, toàn bộ 82/105 = 78,1 %, sai 0/139; cột `has_name` chốt tay trong `lens_set.csv`; RAW tải theo sha256; xem verification.md)

## T-P10-15 — Golden SYN-GRID/SYN-CA + preview vs export
- **Refs:** REQ-P10-06, REQ-P10-17, AC-P10-04, AC-P10-07
- **Depends:** T-P10-09, T-P10-12, T-P10-13
- **Files:** `crates/literaw-golden/tests/geometry.rs`, `testdata/golden/geometry/` (baseline, duyệt Imaging)
- **Mô tả:** Sai số điểm lưới, SSIM preview/export, viền TCA.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-GEO-001, TC-GOLD-OPT-001
- **DoD:** DoD chung + test "Test trước" xanh; baseline Imaging ký.
- **Trạng thái:** Done (PR #338; test ở `crates/literaw-testkit/tests/geometry_golden.rs` theo CHG-0028; baseline chờ Imaging ký; preview bilinear chưa đạt giảm viền 70 %)

## T-P10-16 — Bench N02/N17/DB/matcher
- **Refs:** REQ-P10-19, AC-P10-12
- **Depends:** T-P10-15
- **Files:** `crates/literaw-gpu/benches/geometry.rs`, `crates/literaw-core/benches/optics_db.rs`
- **Mô tả:** criterion theo §5; ngưỡng hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-GEO-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #352)

## T-P10-17 — i18n, ghi công DB CC-BY-SA, ADR clean-room (đề xuất), CHG `outOfBounds`
- **Refs:** spec §6, §8, REQ-P10-01, REQ-P10-14, 01_OSS §16
- **Depends:** T-P10-01, T-P10-02, T-P10-03, T-P10-04, T-P10-05, T-P10-06, T-P10-07, T-P10-08, T-P10-09, T-P10-10, T-P10-11, T-P10-12, T-P10-13, T-P10-14, T-P10-15, T-P10-16, T-P10-18, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `resources/lensfun-db/ATTRIBUTION.md`, `docs/04-architecture/adr/` (ADR clean-room lensfun, đề xuất), `specs/changes/` (CHG nhỏ `outOfBounds` trên `dev://render-state` nếu chưa có)
- **Mô tả:** Key `edit.crop.{perspective_*, constrain, straighten_tool}`, `edit.optics.{profile_none, profile_manual, db_attribution, ca_auto}` + tooltip (4 trường, ≤ 80 ký tự); tệp ghi công CC-BY-SA (Legal duyệt, `V-P10-Q03`); soạn ADR clean-room (đề xuất, Q-P10-03) và CHG nhỏ bổ sung `outOfBounds?: boolean` cho `dev://render-state` (F04/P02). (Không tạo CHG cho `perspective.aspect`/defringe — đã hoãn v1.1 theo Q-P10-04/06.)
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` xanh + `cargo run -q -p speclint -- check specs docs` xanh
- **DoD:** DoD chung; Legal ký ghi công; ADR (Opus review) và CHG gửi duyệt.
- **Trạng thái:** In Progress (PR #392: key vi/en, tooltip, ADR-015 (đề xuất), CHG-0059/0060 (Review); chờ Legal ký ghi công V-P10-Q03 và Tech Lead duyệt CHG)

## T-P10-18 — Spike S-P10-1: xác minh hộp đen chuẩn hóa bán kính `R_n`/`R_n_vig` trên 5 ống kính thật
- **Refs:** REQ-P10-03, REQ-P10-07, plan §2.2, §2.6, §6, DEC-057
- **Depends:** T-P10-01
- **Files:** `tools/ref/lens_grid_verify.py` (dev-only), `specs/features/SPEC-P10-optics-geometry/verification.md` (cập nhật §3 `V-P10-Q01`)
- **Mô tả:** Timebox 1 ngày, clean-room (chỉ dùng tài liệu công khai lensfun + ảnh lưới chụp thật trên 5 ống kính thuộc FF/APS-C/MFT, không đọc mã LGPL lensfun); xác minh công thức `R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / √(1 + a_cal²)` và `R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal)` cho sai số hình học < 0,3 px và độ đồng đều vignette ≤ 1 %. Hoàn thành trước khi chốt `T-P10-07`.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** TC-UNIT-OPT-002 (kịch bản đối chiếu công thức trên 5 ống kính FF/APS-C/MFT, `V-P10-Q01`)
- **DoD:** DoD chung; kết luận `V-P10-Q01` ghi vào `verification.md` và được Imaging + Legal ký.
- **Trạng thái:** In Progress (PR #165: công cụ + selftest tổng hợp xanh; chờ ảnh lưới/flat-field thật 5 ống kính, chạy `check`, Imaging + Legal ký)

## T-P10-19 — Command `geom_rotate`, `geom_fit_crop` theo phiên và khung chưa crop
- **Refs:** CHG-0085, REQ-P10-09
- **Depends:** T-P11-20
- **Files:** `crates/literaw-app/src/ipc/{geom.rs,mod.rs}`, `crates/literaw-app/{build.rs,capabilities/**}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/tests/geom_ipc.rs`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** Bọc hai hàm đã có thành command theo `sessionId`; xoay 90° và lật ghi một bước History. Cho phép yêu cầu khung toàn ảnh trước crop (khung P) khi công cụ Crop đang mở.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** xoay 4 lần về như cũ; `geom_fit_crop` luôn nằm trong ảnh; khung chưa crop có kích thước khung P; undo một bước
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings (Rust) hoặc lint, check (UI)
  - [x] verification.md ghi kết quả và phần còn thiếu
- **Trạng thái:** Done (PR #652)

## T-P10-20 — Áp vignette ống kính mặc định trước demosaic
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P10-07, REQ-P10-20, contracts/geom_types.rs
- **Depends:** T-P10-07, T-P10-10, T-P11-20, T-P11-21, T-P12-11
- **Files:** `crates/literaw-core/src/{graph/develop.rs,pyramid/build.rs,nodes/demosaic/mod.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Dùng cùng cách resolve hệ số lens từ EXIF và DB cho seed RAW của preview và export. Áp CPU N02 đã có trên CFA ngay sau N01, trước cả half-size và full demosaic; preview GPU có thể dùng seed đã sửa. Khóa seed/pyramid theo hệ số và kích thước nguồn, dựng lại khi bật/tắt, thay profile hoặc đổi mức vignette, áp đúng một lần. #648 chấp nhận xuất ảnh có vignette mặc định sau khi đã cấp seed đúng.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GEO-005, TC-GOLD-OPT-001 và TC-INT-PIPE-010 qua executor preview + export. Mở RAW có EXIF khớp profile và vignette có hiệu lực với toàn bộ mặc định; tâm giữ mức, góc sáng theo CPU chuẩn, xuất thành công và khớp preview. Tắt/bật lại, thay mức và kiểm ca thiếu profile; chạy cả preview CPU và preview GPU dùng seed đã sửa.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #672)

## T-P10-21 — Dùng TCA tự động trong GeomMap chung
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P10-05, REQ-P10-06, AC-P10-04, contracts/geom_types.rs
- **Depends:** T-P03-25, T-P10-13, T-P10-19
- **Files:** `crates/literaw-core/src/{geom/map.rs,optics/resolve.rs,optics/autoca.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối resolve_tca và AutoTcaCache của T-P10-13 vào cách dựng GeomMap dùng cho hai đường. Dùng TCA profile khi đã có; với ca hợp lệ cần ước lượng, dùng cùng mẫu ảnh L1 và khóa nhận dạng ảnh/phiên bản. Tôn trọng lens.enable và lens.ca, dùng cùng hệ số trong warp CPU/GPU và tile planner.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-OPT-001, TC-INT-GEO-001 và TC-INT-PIPE-010 qua executor preview + export. RAW có viền màu với TCA profile vắng mặt, đo viền giảm đúng ngưỡng và parity sau crop/rotate. Kiểm thêm khi có TCA profile, khi tắt CA và khi đổi level/đổi ảnh.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #724)
