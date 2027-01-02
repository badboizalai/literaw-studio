---
id: TASKS-P04
spec: SPEC-P04
status: Draft
---
# Tasks — SPEC-P04 Color pipeline

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; ma trận chỉ dựng từ primaries (không chép hằng số tay trừ Bradford/Oklab có test đối chiếu nguồn); không commit DCP/ICC bên thứ ba; golden chỉ cập nhật khi Imaging duyệt; i18n vi+en cho key mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

**Routing:** Opus = toán màu nền/DNG/ICC review; Sonnet = cài đặt; Haiku = bảng dữ liệu, bench, i18n.

Đồ thị: `01 → 02 → 03 → 04`; `01 → 05`; `{03, 05, T-P05-03} → 06 → 07`; `{01} → 08`; `{07, 08} → 09 → 10`; `{03} → 11 → 12`; `{09, 05} → 13`; `{06} → 14`; `{02, 03} → 15`; `{07, 10, 12} → 16 → 17`; `{12} → 18`; `— → 19`; `{03,07} → 20`; tất cả → 21. IMP: IMP-COL-001, -002, -003, -005, IMP-GPU-008 (phần N05/N06), IMP-GPU-015.

## T-P04-01 — `literaw-color`: primaries → ma trận, Bradford, xy↔XYZ, OETF/EOTF
- **Refs:** REQ-P04-01..03, AC-P04-01, AC-P04-07 (phần OETF), plan §3.1–3.2, §3.8 (OETF)
- **Depends:** SPEC-F00
- **Files:** `crates/literaw-color/src/{primaries,cat,transfer}.rs`, tests
- **Mô tả:** `literaw-color`: primaries → ma trận, Bradford, xy↔XYZ, OETF/EOTF.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review hằng số)
- **Test trước:** TC-UNIT-COLOR-004 (Rec.2020 thay ProPhoto: D65 → (1,1,1)), -005, -006, -007, -008
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #18)

## T-P04-02 — CCT ↔ xy, Duv (dùng chung P05)
- **Refs:** REQ-P04-05, plan §3.3; SPEC-P05 plan §WB
- **Depends:** T-P04-01
- **Files:** `crates/literaw-color/src/cct.rs`, tests
- **Mô tả:** CCT ↔ xy, Duv (dùng chung P05).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-025 (planck_xy khớp bảng CIE 15:2018 ±1e-4 tại 2000/2856/4000/5000/6504/10000 K; round-trip CCT ≤ 1 K trong 2000–20000 K; Duv dấu: dương = xanh lá)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #31)

## T-P04-03 — DNG camera model: nội suy mired, neutral ↔ xy, `cam_to_work`
- **Refs:** REQ-P04-04..07, AC-P04-02, AC-P04-03, plan §3.3
- **Depends:** T-P04-02, SPEC-P01 (`ColorData`)
- **Files:** `crates/literaw-color/src/dng.rs`, tests
- **Mô tả:** DNG camera model: nội suy mired, neutral ↔ xy, `cam_to_work`.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-015, TC-UNIT-COLOR-016 (lặp hội tụ ≤ 30, round-trip CN < 1e-6, không hội tụ → warn), TC-UNIT-COLOR-017 (3 nguồn: trắng → trắng ± 1e-5; ưu tiên nguồn)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #51)

## T-P04-04 — Gamut compression (CPU) + property
- **Refs:** REQ-P04-08, AC-P04-04, plan §3.4
- **Depends:** T-P04-01
- **Files:** `crates/literaw-color/src/gamut.rs` (compress), tests
- **Mô tả:** Gamut compression (CPU) + property.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-018 (identity bit khi d ≤ t, ≥ 0 khi d ≤ L, đơn điệu, C¹ tại t, không kênh nào giảm — CHG-011)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #40)

## T-P04-05 — Oklab/OkLCh + ΔE2000 + MT-0 (CPU)
- **Refs:** REQ-P04-16, AC-P04-10, plan §3.7, §3.10
- **Depends:** T-P04-01
- **Files:** `crates/literaw-color/src/{oklab,measure}.rs`, tests
- **Mô tả:** Oklab/OkLCh + ΔE2000 + MT-0 (CPU).
- **Routing:** model=sonnet · effort=medium · agent=test-writer + implementer-rust
- **Test trước:** TC-UNIT-COLOR-010 (34 cặp Sharma), -011, TC-UNIT-COLOR-022 (Oklab round-trip, cbrt âm), TC-UNIT-COLOR-012 (NaN)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #46)

## T-P04-06 — MT-1 / MT-1cam (cần DRT v1 của P05) + API `image_stats`
- **Refs:** REQ-P04-16, plan §3.10
- **Depends:** T-P04-03, T-P04-05, **SPEC-P05 T-P05-03 (DRT v1 CPU)**
- **Files:** `crates/literaw-color/src/measure.rs`, `crates/literaw-testkit/src/color_compare.rs`, tests
- **Mô tả:** MT-1 / MT-1cam (cần DRT v1 của P05) + API `image_stats`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-022 (MT-1 xám 0.18 → L* 49.5 ± 1.5), self-test stats (p95 trên dữ liệu biết trước)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #192)

## T-P04-07 — N05+N06 fused: CPU ref + `color_base.wgsl` (không DCP) + parity
- **Refs:** REQ-P04-06, -08, -17, -19, -22, AC-P04-11, IMP-GPU-008
- **Depends:** T-P04-04, T-P04-06, SPEC-P03 T-P03-09, SPEC-P02 T-P02-10
- **Files:** `crates/literaw-core/src/nodes/color_base.rs`, `crates/literaw-gpu/shaders/color/{common,color_base}.wgsl`, `crates/literaw-gpu/src/nodes/color_base.rs`, tests
- **Mô tả:** `wb_mul` nhận từ `literaw-core::nodes::wb` (P05; stub = as-shot cho tới T-P05-05); cache key ext `camera_model_hash`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-COLOR-001 (N05+N06), TC-UNIT-COLOR-024 (offset uniform 224 B khớp naga), TC-INT-PIPE-019
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #274)

## T-P04-08 — Spike moxcms (1 ngày, timebox): đọc ICC matrix/LUT, transform f32, ghi ICC, so lcms2
- **Refs:** Q-P04-05, REQ-P04-13, -21
- **Depends:** T-P04-01
- **Files:** `spikes/moxcms-eval/**` (trên main, Hiến chương 13.1, CHG-014), báo cáo trong `verification.md` §3
- **Mô tả:** Spike moxcms (1 ngày, timebox): đọc ICC matrix/LUT, transform f32, ghi ICC, so lcms2.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus đọc báo cáo → cập nhật Q-P04-05)
- **Test trước:** kịch bản đo: 17³ lưới, sRGB/P3/AdobeRGB/Rec.2020 + 1 LUT profile; ΔE moxcms vs lcms2
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #32)

## T-P04-09 — `icc.rs`: transform cache + bake LUT 65³ + `icc_bytes_for`
- **Refs:** REQ-P04-13, -21, AC-P04-06, AC-P04-15
- **Depends:** T-P04-07, T-P04-08
- **Files:** `crates/literaw-color/src/icc.rs`, `tools/icc-gen/**` (nếu fallback), tests
- **Mô tả:** `icc.rs`: transform cache + bake LUT 65³ + `icc_bytes_for`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-COLOR-004 (LUT vs moxcms trực tiếp), TC-UNIT-COLOR-023 (ICC nhúng hợp lệ, primaries/TRC ≤ 1e-4, mô tả trung tính), TC-PERF-COLOR-003 (bake ≤ 150 ms)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #281)

## T-P04-10 — N18 output transform: gamut map Oklab + OETF + dither (CPU ref + `output.wgsl`)
- **Refs:** REQ-P04-12..14, AC-P04-06, AC-P04-07, IMP-GPU-015
- **Depends:** T-P04-09, SPEC-P05 T-P05-04 (DRT WGSL)
- **Files:** `crates/literaw-core/src/nodes/output.rs`, `crates/literaw-color/src/gamut.rs` (map), `crates/literaw-gpu/shaders/color/{output,oklab,transfer,lut3d,bluenoise}.wgsl`, `assets/bluenoise64.r16` (sinh bởi `tools/golden-gen`), tests
- **Mô tả:** N18 output transform: gamut map Oklab + OETF + dither (CPU ref + `output.wgsl`).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-009 (hue < 1°), TC-UNIT-COLOR-020 (knee: trong gamut đổi ≤ ΔE 0.3; chia đôi 8 vòng sai ≤ C_b/256), TC-UNIT-COLOR-021 (dither không lỗ histogram, xác định theo toạ độ toàn ảnh → tile = full), TC-INT-COLOR-001 (N18)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #317)

## T-P04-11 — Parser DCP + fuzz target `dcp_parse` + `tools/dcp-gen`
- **Refs:** REQ-P04-10, AC-P04-05
- **Depends:** T-P04-03
- **Files:** `crates/literaw-color/src/dcp.rs`, `fuzz/fuzz_targets/dcp_parse.rs`, `tools/dcp-gen/**`, tests
- **Mô tả:** Parser DCP + fuzz target `dcp_parse` + `tools/dcp-gen`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review an toàn parser)
- **Test trước:** TC-UNIT-COLOR-019 (5 tệp hỏng → lỗi kiểm soát; fuzz 10 000 mẫu 0 crash), đọc đúng tag từ DCP-SYN
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #66)

## T-P04-12 — Áp HSM/LookTable (CPU + GPU `HAS_DCP`) + intensity + `tools/dcp-ref`
- **Refs:** REQ-P04-09, AC-P04-05, plan §3.5
- **Depends:** T-P04-11, T-P04-07
- **Files:** `crates/literaw-color/src/dcp.rs` (eval), `crates/literaw-gpu/shaders/color/color_base.wgsl` (nhánh DCP), `tools/dcp-ref/` (Python, viết từ DNG Spec), tests
- **Mô tả:** Áp HSM/LookTable (CPU + GPU `HAS_DCP`) + intensity + `tools/dcp-ref`.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-COLOR-003 (≤ 0.1 vs dcp-ref), quấn hue 359°→0° liên tục, intensity 0 = matrix-only (bit), 200 = ngoại suy
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #312)

## T-P04-13 — N06-RGB: nguồn RGB qua ICC → working → DRT⁻¹
- **Refs:** REQ-P04-15, AC-P04-09, REQ-P02-22
- **Depends:** T-P04-09, T-P04-05, SPEC-P05 T-P05-03 (DRT⁻¹)
- **Files:** `crates/literaw-core/src/nodes/rgb_input.rs`, `crates/literaw-gpu/shaders/color/rgb_input.wgsl`, tests
- **Mô tả:** N06-RGB: nguồn RGB qua ICC → working → DRT⁻¹.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-COLOR-005, TC-INT-PIPE-018
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #476)

## T-P04-14 — `ProfileStore` + `.lrprofile.json` + profile builtin `camera_matrix`, `vn_neutral` v0
- **Refs:** REQ-P04-07, plan §3.6, `contracts/lrprofile.schema.json`, Q-P04-03
- **Depends:** T-P04-07
- **Files:** `crates/literaw-color/src/lrprofile.rs`, `crates/literaw-app/src/profiles/store.rs`, `assets/profiles/*.lrprofile.json`, tests
- **Mô tả:** `ProfileStore` + `.lrprofile.json` + profile builtin `camera_matrix`, `vn_neutral` v0.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** schema sinh (schemars) = contract (diff rỗng ngữ nghĩa); `vn_neutral` v0 = `camera_matrix` (bit)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #331)

## T-P04-15 — IPC `dev_list_profiles`, `profile_import_dcp` (+ ErrorCode, specta)
- **Refs:** REQ-P04-10, -11, §7 spec
- **Depends:** T-P04-11, T-P04-14, SPEC-F04 T-F04-03
- **Files:** `crates/literaw-app/src/profiles/commands.rs`, `crates/literaw-app/tests/profiles_ipc.rs`, `specs/.../SPEC-F04.../error-codes.json` **không sửa** — đề xuất key qua CHG nếu thiếu
- **Mô tả:** IPC `dev_list_profiles`, `profile_import_dcp` (+ ErrorCode, specta).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-COLOR-002 (import DCP hợp lệ → id `dcp:<hash>`, chép vào APPDATA; hỏng → `E_INVALID_ARG`; policy 2 không chép vào preset export)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #491)

## T-P04-16 — PreviewTarget từ PreviewSink (srgb/display-p3) + đường ICC màn hình (native surface, Windows)
- **Refs:** REQ-P04-14, AC-P04-08, Q-P04-07
- **Depends:** T-P04-10, SPEC-F02 (ADR kết quả)
- **Files:** `crates/literaw-app/src/display/{target,win_icc}.rs`, tests
- **Mô tả:** PreviewTarget từ PreviewSink (srgb/display-p3) + đường ICC màn hình (native surface, Windows).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** unit chọn target theo caps; đổi màn hình → `ctx.display_profile` đổi → key N18 đổi; TC-INT-COLOR-003 (thủ công, colorimeter, ghi verification)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #488)

## T-P04-17 — `tools/cc-synth` (SYN-CC) + golden ColorChecker (SYN-CC gate; CC-RAW khung báo cáo)
- **Refs:** REQ-P04-18, AC-P04-12, plan §3.11, Q-P04-12
- **Depends:** T-P04-06, SPEC-P03 T-P03-02 (re-mosaic)
- **Files:** `tools/cc-synth/**`, `crates/literaw-golden/tests/colorchecker.rs`, `testdata/color/syn-cc/**`
- **Mô tả:** `tools/cc-synth` (SYN-CC) + golden ColorChecker (SYN-CC gate; CC-RAW khung báo cáo).
- **Routing:** model=opus · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-COLOR-001; TC-GOLD-COLOR-002 chạy ở chế độ `report_only` cho tới khi có CC-RAW + `vn_neutral` v1
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #465)

## T-P04-18 — Golden hồi quy G2/G6 + parity nightly (dgpu, software, DX12/Vulkan)
- **Refs:** AC-P04-11, TC-GOLD-COLOR-006
- **Depends:** T-P04-12, T-P04-13
- **Files:** `crates/literaw-golden/tests/color_g2.rs`, `.github/workflows/nightly.yml` (thêm job)
- **Mô tả:** Golden hồi quy G2/G6 + parity nightly (dgpu, software, DX12/Vulkan).
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-GOLD-COLOR-006, TC-INT-PIPE-016
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #515)

## T-P04-19 — i18n: `edit.profile.intensity`, `edit.profile.import_dcp`, `edit.profile.name.*`, `common.error.{profile_invalid,icc_invalid}` + guide
- **Refs:** spec §6
- **Depends:** SPEC-F05 T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/{vi,en}/03-chinh-sua-co-ban.md` (mục profile)
- **Mô tả:** i18n: `edit.profile.intensity`, `edit.profile.import_dcp`, `edit.profile.name.*`, `common.error.{profile_invalid,icc_invalid}` + guide.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check`, TC-UNIT-PARAM-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #29)

## T-P04-20 — Benchmark N06/N18 Tier A/B/C + profile switch e2e + baseline
- **Refs:** spec §5, AC-P04-13, AC-P04-14
- **Depends:** T-P04-07, T-P04-10
- **Files:** `crates/literaw-gpu/benches/color.rs`, `bench/baselines/color.json`, `crates/literaw-app/tests/profile_switch_perf.rs`
- **Mô tả:** Benchmark N06/N18 Tier A/B/C + profile switch e2e + baseline.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-COLOR-001, -002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P04-21 — CHG đề xuất (working space docs, `adobe_standard`→`camera_matrix`, NFR-035, P01 ColorData) + Verification + RTM
- **Refs:** Q-P04-01..03, Q-P04-09, mọi AC-P04-*
- **Depends:** tất cả
- **Files:** `specs/changes/CHG-<n>-color-pipeline-alignment.md`, `specs/features/SPEC-P04-color-pipeline/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** CHG đề xuất (working space docs, `adobe_standard`→`camera_matrix`, NFR-035, P01 ColorData) + Verification + RTM.
- **Routing:** model=opus · effort=medium · agent=spec-writer + reviewer
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #55)
- **Chi phí agent (ghi sau):** tokens/thời gian

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-COLOR-016…025, TC-GOLD-COLOR-001…006, TC-INT-COLOR-001…003, TC-PERF-COLOR-001…003. TC sửa nội dung: TC-UNIT-COLOR-004 (ProPhoto → Rec.2020, DEC-019).

## T-P04-CHG12-01 — Áp CHG-012 vào tài liệu màu, NFR và kế hoạch QA
- **Refs:** CHG-012
- **Depends:** T-P04-21
- **Files:** `docs/03-requirements/{01_SRS_FUNCTIONAL,02_NFR,05_ACCEPTANCE_CRITERIA_MVP}.md`, `docs/04-architecture/03_COLOR_SCIENCE.md`, `docs/08-qa/*.md`
- **Mô tả:** áp đúng phần Delta và "Tài liệu cần cập nhật" của CHG-012.
- **Routing:** model=haiku · effort=low · agent=docs
- **Test trước:** n/a
- **DoD:** speclint 0 lỗi; mọi mục "Sau" trong CHG có mặt trong tài liệu đích, không đổi gì ngoài CHG.
- **Trạng thái:** Done (PR #260)

## T-P04-22 — Áp DCP và LrProfile thực tế trong N06
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P04-09, REQ-P04-22, AC-P04-05, contracts/color_types.rs
- **Depends:** T-P05-35, T-P04-12, T-P04-14, T-P04-15
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/color_base.rs,nodes/exposure.rs}`, `crates/literaw-app/src/profiles/{commands,store}.rs`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Dùng cùng trình resolve ID profile từ kho cục bộ cho hai đường. Cấp thông số ma trận/white point, HSM/Look/intensity và offset base EV theo hợp đồng P04/P05. Dùng ColorBase CPU với toán DcpTables sẵn có và GPU khi đã cấp bảng/uniform tương ứng. Gắn hash dữ liệu đã resolve vào key và giữ hành vi import/kiểm lỗi của P04.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-COLOR-003, TC-INT-COLOR-002 và TC-INT-PIPE-010 qua executor preview + export. RAW với DCP có bảng không trung tính và LrProfile có override được hỗ trợ, kiểm đổi ID, intensity 0/100/200 và tái mở từ sidecar. Đo thay đổi đúng tham chiếu profile, parity của từng ca và cache miss sau đổi profile.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #756)
