---
id: TASKS-P05
spec: SPEC-P05
status: Draft
---
# Tasks — SPEC-P05 WB, Exposure, Tone, Presence, DRT v1

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** (commit test đỏ trước cài đặt) và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `*Consts` (không rải số ma thuật); không đọc/chép mã GPL (darktable filmic/sigmoid/AgX/"inpaint opposed", RawTherapee, RapidRAW) — PR có mục **"Nguồn tham khảo"** (spec này + bài báo plan §9); không cập nhật golden để ép xanh; i18n vi+en cùng PR khi thêm key; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

**Routing:** Opus = toán/thiết kế số học, spike thẩm mỹ, review; Sonnet = cài đặt CPU/GPU; Haiku = dữ liệu test, bench, i18n. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {03, 05, 10}`; `02 → {08, 12, 16, 17, 20, 22}`; `03 → 04`; `05 → {06, 20, 21}`; `01 → 07 → 08 → 09`; `10 → 11 → 12`; `10 → 13 → 14`; `15 → {16, 19}`; `{11, 15} → 16 → 18`; `{11} → 17 → 18`; `{20} → 22`; `{12, 18} → 24`; `{09, 12, 14, 18, 19} → 25`; `{02, 12, 14} → 26`; `— → 23`; tất cả → 27. Liên spec: **T-P05-03 → T-P04-06, T-P04-13**; **T-P05-04 → T-P04-10**; **T-P05-05 → T-P04-07 (wb_mul thật)**; **T-P05-07 → T-P03-09 (trait)**; **T-P05-19 → SPEC-P07 (N11)**. IMP: IMP-GPU-008 (phần N05/N07), IMP-GPU-009, IMP-GPU-010, IMP-PIPE-008, IMP-COL-008 (dùng skin band).

## T-P05-01 — Contracts: `*Resolved`, `*Consts`, struct GPU (bytemuck) + test offset naga
- **Refs:** `contracts/tone_types.rs`, `contracts/tone_uniforms.wgsl`, REQ-P05-21
- **Depends:** SPEC-P02 T-P02-01 (params), SPEC-F02/IMP-GPU-003 (PassBuilder + naga)
- **Files:** `crates/literaw-core/src/nodes/{wb,exposure,tone,presence}.rs` (kiểu + `from_params`, `is_identity`), `crates/literaw-gpu/shaders/{color,tone,presence,hl}/common.wgsl`, tests
- **Mô tả:** Contracts: `*Resolved`, `*Consts`, struct GPU (bytemuck) + test offset naga.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust (Opus review layout)
- **Test trước:** TC-UNIT-TONE-005 (size_of DrtParams 128, HlParams 64, ToneParams 112, PresenceParams 160, VibSatParams 32; offset = naga reflect), `is_identity` đúng cho params mặc định
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done

## T-P05-02 — Testkit: SYN-WB, SYN-HL, SYN-EDGE, SYN-EXP, SYN-SKIN + metric (angular, halo, texture energy)
- **Refs:** `contracts/golden-manifest.json`, plan §4.4, §13
- **Depends:** SPEC-P04 T-P04-17 (`tools/cc-synth` camera ảo), SPEC-P03 T-P03-02 (re-mosaic), SPEC-P02 T-P02-12 (golden harness)
- **Files:** `tools/golden-gen/src/{syn_wb,syn_hl,syn_edge,syn_exp,syn_skin}.rs`, `crates/literaw-testkit/src/tone_metrics.rs`, tests
- **Mô tả:** Testkit: SYN-WB, SYN-HL, SYN-EDGE, SYN-EXP, SYN-SKIN + metric (angular, halo, texture energy).
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** self-test metric: angular(e, e) = 0; halo(bước lý tưởng không xử lý) = 0; halo(bước có overshoot tổng hợp 5 L\*) = 5 ± 0,1; sinh lại cùng seed ⇒ sha256 giống
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #479)

## T-P05-03 — DRT v1 CPU (`literaw-color::drt`): forward/inverse, M_in từ hằng, `gpu_params`
- **Refs:** REQ-P05-18, AC-P05-12, plan §7
- **Depends:** T-P05-01, SPEC-P04 T-P04-01 (primaries/hệ số Y)
- **Files:** `crates/literaw-color/src/drt.rs`, tests
- **Mô tả:** DRT v1 CPU (`literaw-color::drt`): forward/inverse, M_in từ hằng, `gpu_params`.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-TONE-003 (round-trip lưới 33³ < 1e-5; F(grey) = grey ± 1e-6; đơn điệu xám 2⁻¹⁶…2⁸; F trung tính ∈ [0,1); bảng giá trị tham chiếu plan §7.1 ± 1 LSB 8-bit)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #147)

## T-P05-04 — DRT WGSL (`color/drt.wgsl`) + parity GPU vs CPU
- **Refs:** REQ-P05-18, AC-P05-12, P04 REQ-P04-12
- **Depends:** T-P05-03
- **Files:** `crates/literaw-gpu/shaders/color/drt.wgsl`, `crates/literaw-gpu/tests/drt_parity.rs`
- **Mô tả:** DRT WGSL (`color/drt.wgsl`) + parity GPU vs CPU.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-TONE-003 (phần GPU: max |Δ| ≤ 2e-6 dgpu, ≤ 4e-6 software), 0 NaN với đầu vào âm/0/2¹⁶
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #159)

## T-P05-05 — WB resolve: temp/tint ↔ multipliers, as_shot (+ fallback D65), lerp mired
- **Refs:** REQ-P05-01..04, -22, -23, AC-P05-01, AC-P05-02, AC-P05-16, plan §2.2–2.3
- **Depends:** T-P05-01, SPEC-P04 T-P04-02 (CCT), T-P04-03 (camera model)
- **Files:** `crates/literaw-core/src/nodes/wb.rs`, tests
- **Mô tả:** WB resolve: temp/tint ↔ multipliers, as_shot (+ fallback D65), lerp mired.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review dấu tint/Duv)
- **Test trước:** TC-UNIT-COLOR-001, -002, -003, TC-UNIT-WB-001 (as_shot bit, fallback + warn), TC-UNIT-TONE-004 (lerp mired)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #200)

## T-P05-06 — Exposure resolve + base EV 4 nguồn + fuse `exposure_gain` vào `color_base`
- **Refs:** REQ-P05-08, -21, AC-P05-05, IMP-GPU-008
- **Depends:** T-P05-05, SPEC-P04 T-P04-07
- **Files:** `crates/literaw-core/src/nodes/exposure.rs`, `crates/literaw-core/src/nodes/color_base.rs` (chỉ phần set `wb_mul`/`exposure_gain`/flag bit4), tests
- **Mô tả:** Exposure resolve + base EV 4 nguồn + fuse `exposure_gain` vào `color_base`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-COLOR-013 (×2/×0,5/×32 < 0,5% sau RGBA16F), fused vs unfused ΔE00 < 0,05, ev = 0 + as_shot ⇒ key passthrough N07
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #489)

## T-P05-07 — `HighlightStage`: trait impl + `off`/`clip` (CPU + `hl_apply.wgsl` nhánh clip) + nối hook P03
- **Refs:** REQ-P05-09, AC-P05-06 (clip), plan §3
- **Depends:** T-P05-01, SPEC-P03 T-P03-09 (hook)
- **Files:** `crates/literaw-core/src/nodes/highlight/{mod,clip}.rs`, `crates/literaw-gpu/shaders/hl/hl_apply.wgsl`, tests
- **Mô tả:** `HighlightStage`: trait impl + `off`/`clip` (CPU + `hl_apply.wgsl` nhánh clip) + nối hook P03.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-TONE-001 (clip: pixel A ≠ 0 ⇒ trung tính, A = 0 bit-identical; off = identity), TC-GOLD-TONE-002 (phần clip, không viền magenta)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #478)

## T-P05-08 — HL `opposed` CPU ref: trường vòng biên + push-pull + áp
- **Refs:** REQ-P05-09, AC-P05-06, plan §3
- **Depends:** T-P05-07, T-P05-02
- **Files:** `crates/literaw-core/src/nodes/highlight/opposed.rs`, tests
- **Mô tả:** HL `opposed` CPU ref: trường vòng biên + push-pull + áp.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-TONE-001 (kênh chưa clip bit-identical, kênh clip không giảm, ≤ 8·L_c, không có ring ⇒ ĉ = 1), TC-GOLD-TONE-002 (hue median ≤ 10°)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #511)

## T-P05-09 — HL `opposed` GPU (`hl_ring`, `hl_pull`, `hl_push`, `hl_apply`) + tile + parity + perf
- **Refs:** REQ-P05-09, -20, §5 spec
- **Depends:** T-P05-08
- **Files:** `crates/literaw-gpu/shaders/hl/*.wgsl`, `crates/literaw-gpu/src/nodes/highlight.rs`, `crates/literaw-gpu/benches/hl.rs`, tests
- **Mô tả:** HL `opposed` GPU (`hl_ring`, `hl_pull`, `hl_push`, `hl_apply`) + tile + parity + perf.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** parity MT-1 vs CPU (mean ≤ 0,1, max ≤ 1,0), tile = full (bit, trường ĉ dùng chung), TC-PERF-TONE-001 (H @L0 ≤ 4/10/40 ms)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-10 — Tone mapping slider CPU: `delta_hs`, `pointwise`, `contrast_phi`, gain — property tests
- **Refs:** REQ-P05-10, -11, AC-P05-07, plan §4.1, §4.3
- **Depends:** T-P05-01
- **Files:** `crates/literaw-core/src/nodes/tone/map.rs`, tests
- **Mô tả:** Tone mapping slider CPU: `delta_hs`, `pointwise`, `contrast_phi`, gain — property tests.
- **Routing:** model=opus · effort=medium · agent=test-writer + implementer-rust
- **Test trước:** TC-UNIT-CURVE-014 (contrast 0 identity, H −100 không sáng hơn), TC-UNIT-COLOR-014 (whites/blacks đơn điệu), TC-UNIT-TONE-002 (lưới 5⁵ + 10⁴ ngẫu nhiên: đơn điệu, dốc ≥ 0,1 tổ hợp / ≥ 0,4 riêng lẻ; Φ C¹ tại 2 và 6; S +100: ℓ = −4 ⇒ +≥ 1,5 EV, ℓ = +3 ⇒ ≤ 0,1 EV)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #60)

## T-P05-11 — N08 guided CPU: fast guided coef grid toàn ảnh + áp theo tile + tối ưu exposure-shift
- **Refs:** REQ-P05-12..14, AC-P05-09, plan §4.2, §10.1, §11
- **Depends:** T-P05-10, SPEC-P02 T-P02-10 (NodeExec, tile)
- **Files:** `crates/literaw-core/src/nodes/tone/{guided,node}.rs`, `crates/literaw-core/src/ops/guided.rs`, tests
- **Mô tả:** N08 guided CPU: fast guided coef grid toàn ảnh + áp theo tile + tối ưu exposure-shift.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** guided tự dẫn: ảnh hằng ⇒ B = ℓ; bước 6 EV ⇒ a ≥ 0,95 tại biên; tile 512 vs full (ΔE00 mean ≤ 0,02, max ≤ 0,2 — TC-INT-PIPE-009); exposure-only ⇒ B' = B + Δ (≤ 1e-5); slider tone đổi ⇒ lưới hệ số cache hit
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #463)

## T-P05-12 — N08 guided GPU (`luma`, `box_h/v`, `guided_coef`, `tone_apply`) + parity + halo golden
- **Refs:** REQ-P05-15, -20, AC-P05-08, AC-P05-14, IMP-GPU-009
- **Depends:** T-P05-11, T-P05-02, T-P05-04 (MT-1)
- **Files:** `crates/literaw-gpu/shaders/{common/box_h,common/box_v,tone/luma,tone/guided_coef,tone/tone_apply}.wgsl`, `crates/literaw-gpu/src/nodes/tone.rs`, tests
- **Mô tả:** N08 guided GPU (`luma`, `box_h/v`, `guided_coef`, `tone_apply`) + parity + halo golden.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-TONE-003 (guided, L0 + L2, halo ≤ ΔL\* 3), TC-INT-PIPE-003 (WB+exp+contrast+HL/Sh max ΔE00 ≤ 0,5), parity MT-1, fallback bilinear thủ công khi thiếu FLOAT32_FILTERABLE
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #494)

## T-P05-13 — N08 LLF CPU ref (Fast LLF K = 8, σ_r = 1 EV)
- **Refs:** REQ-P05-12, plan §4.5
- **Depends:** T-P05-10
- **Files:** `crates/literaw-core/src/nodes/tone/llf.rs`, `crates/literaw-core/src/ops/pyramid.rs`, tests
- **Mô tả:** N08 LLF CPU ref (Fast LLF K = 8, σ_r = 1 EV).
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** Δ = 0 ⇒ identity (≤ 1e-5 EV); ảnh phẳng ⇒ = guided pointwise; TC-GOLD-TONE-003 (llf, CPU) halo ≤ 3; tile (mức ≥ 3 toàn ảnh) vs full
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #85)

## T-P05-14 — N08 LLF GPU (`llf_gauss_down`, `llf_remap_lap`, `llf_accum`, `llf_collapse`) + tile + perf
- **Refs:** REQ-P05-12, -20, §5 spec, IMP-GPU-009
- **Depends:** T-P05-13, T-P05-12
- **Files:** `crates/literaw-gpu/shaders/tone/llf_*.wgsl`, `crates/literaw-gpu/src/nodes/tone_llf.rs`, `crates/literaw-gpu/benches/tone.rs`, tests
- **Mô tả:** N08 LLF GPU (`llf_gauss_down`, `llf_remap_lap`, `llf_accum`, `llf_collapse`) + tile + perf.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** parity MT-1 vs CPU; VRAM @L2 ≤ 48 MB; TC-PERF-TONE-001 (llf @L2 ≤ 6/15/50 ms, @L0 ≤ 60/150/600 ms); vượt ngân sách Tier C ⇒ fallback guided + cảnh báo
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-15 — `ops::skin` (SkinBand v1) + `ops::vibsat` CPU
- **Refs:** REQ-P05-17, -17b, AC-P05-11, plan §6
- **Depends:** T-P05-01, SPEC-P04 T-P04-05 (Oklab)
- **Files:** `crates/literaw-core/src/ops/{skin,vibsat}.rs`, tests
- **Mô tả:** `ops::skin` (SkinBand v1) + `ops::vibsat` CPU.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CURVE-012 (sat −100 ⇒ C = 0, L ± 1e-4), TC-UNIT-CURVE-015 (vibrance: da tăng ít hơn ngoài band — chuyển thang Oklab, Q-P05-09), TC-GOLD-TONE-005 (vib +50 da ≤ 8%, sat +50 = 50%, hue ≤ 1°)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** In Progress (PR #150) — TC-GOLD-TONE-005 một phần: chờ duyệt gate ≤ 8% ở mép band (verification.md §6)

## T-P05-16 — N10 texture + clarity CPU (DoG có suy giảm biên, clarity guided + midtone, skin_protect dương)
- **Refs:** REQ-P05-13, -16, -17, AC-P05-10, plan §5.2–5.3
- **Depends:** T-P05-11 (guided), T-P05-15 (skin), T-P05-02
- **Files:** `crates/literaw-core/src/nodes/presence/{texture,clarity,node}.rs`, tests
- **Mô tả:** N10 texture + clarity CPU (DoG có suy giảm biên, clarity guided + midtone, skin_protect dương).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** slider 0 ⇒ identity; texture −100 trên nhiễu dải σ₁–σ₂ giảm năng lượng ≥ 80%; skin_protect: tỉ lệ năng lượng da (+100) ≤ 0,55, âm không đổi (TC-GOLD-TONE-004 phần CPU); σ kẹp 0,5 px ở L2
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #497)

## T-P05-17 — N10 dehaze CPU (S, A, dark channel min filter, guided(dc) độc lập d, ±)
- **Refs:** REQ-P05-16, plan §5.1
- **Depends:** T-P05-11
- **Files:** `crates/literaw-core/src/nodes/presence/dehaze.rs`, `crates/literaw-core/src/ops/minfilter.rs`, tests
- **Mô tả:** N10 dehaze CPU (S, A, dark channel min filter, guided(dc) độc lập d, ±).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** cảnh tổng hợp J·t + A(1−t) (t cố định từng cảnh 0,3…0,9, ω = 0,95, CHG-0075 A) ⇒ dehaze +100 khôi phục J với trung bình ΔE00 mean ≤ 3,5 và giảm ≥ 70% so với ảnh sương tại từng t; d = 0 identity; d < 0 thêm sương đơn điệu; không âm; cache t̂ không đổi khi đổi d
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #524)

## T-P05-18 — N10 GPU (`gauss_h/v`, `min_h/v`, `presence_apply` + override) + parity + perf
- **Refs:** REQ-P05-16, -20, AC-P05-10, AC-P05-14, IMP-GPU-010
- **Depends:** T-P05-16, T-P05-17, T-P05-12 (box/guided kernels)
- **Files:** `crates/literaw-gpu/shaders/{presence/*,common/min_h,common/min_v}.wgsl`, `crates/literaw-gpu/src/nodes/presence.rs`, `crates/literaw-gpu/benches/presence.rs`, tests
- **Mô tả:** N10 GPU (`gauss_h/v`, `min_h/v`, `presence_apply` + override) + parity + perf.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-005 (SSIM ≥ 0,995 + ΔE00 p95 ≤ 0,5), TC-GOLD-TONE-004, TC-PERF-TONE-001 (N10 @L2 ≤ 3/8/25 ms), tile = full
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-19 — WGSL `skin.wgsl` + `vibsat.wgsl` (fn) + bàn giao P07 (N11)
- **Refs:** REQ-P05-17b, Q-P05-02
- **Depends:** T-P05-15, SPEC-P04 T-P04-10 (oklab.wgsl)
- **Files:** `crates/literaw-gpu/shaders/color/{skin,vibsat}.wgsl`, `crates/literaw-gpu/tests/vibsat_parity.rs`
- **Mô tả:** WGSL `skin.wgsl` + `vibsat.wgsl` (fn) + bàn giao P07 (N11).
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** kernel test bọc fn: GPU vs CPU max |ΔC| ≤ 1e-5, TC-GOLD-TONE-005 (GPU)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #328)

## T-P05-20 — Auto WB (shades-of-gray p = 6, loại trừ, `AutoWbCache`) + golden SYN-WB
- **Refs:** REQ-P05-05, AC-P05-03, IMP-PIPE-008, plan §2.4
- **Depends:** T-P05-05, T-P05-15 (skin), T-P05-02
- **Files:** `crates/literaw-core/src/stats/awb.rs`, tests
- **Mô tả:** Auto WB (shades-of-gray p = 6, loại trừ, `AutoWbCache`) + golden SYN-WB.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-TONE-001 (median ≤ 3°, max ≤ 8°, da 40% ≤ 2°, bit-identical 2 lần); readback L3 + tính ≤ 20 ms (TC-PERF-TONE-003)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-21 — IPC `dev_wb_info`, `dev_wb_pick` (+ lỗi, specta) + eyedropper ΔE xám
- **Refs:** REQ-P05-04, -06, -07, AC-P05-04, FR-021
- **Depends:** T-P05-05, SPEC-F04 T-F04-03, SPEC-P10 (`map_view_to_source`, stub identity khi chưa có)
- **Files:** `crates/literaw-app/src/develop/wb_commands.rs`, `crates/literaw-app/tests/wb_ipc.rs`
- **Mô tả:** IPC `dev_wb_info`, `dev_wb_pick` (+ lỗi, specta) + eyedropper ΔE xám.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-TONE-001 (chấm thẻ xám ⇒ ΔE00 < 2; vùng clip ⇒ `E_INVALID_ARG`; ngoài biên ⇒ `clamped`), toạ độ ngoài ảnh ⇒ `E_INVALID_ARG{reason:"out_of_bounds"}`
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-22 — Auto tone v0 + IPC `dev_auto_tone` (patch 1 undo)
- **Refs:** REQ-P05-19, AC-P05-13, FR-026, plan §8
- **Depends:** T-P05-20, T-P05-02
- **Files:** `crates/literaw-core/src/stats/auto_tone.rs`, `crates/literaw-app/src/develop/auto_commands.rs`, tests
- **Mô tả:** Auto tone v0 + IPC `dev_auto_tone` (patch 1 undo).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-TONE-003 (SYN-EXP |ℓ_key| ≤ 0,5 EV, low-key cố ý không bị kéo > +1 EV, deterministic, ≤ 20 ms); patch chỉ chứa các path cho phép
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-23 — i18n + tooltip 4 trường + guide: wb_mode, highlight_recovery, tone_method, texture_skin_protect, wb.picker, wb.preset.*, toast/lỗi
- **Refs:** spec §6, P02 path-to-node §3
- **Depends:** SPEC-F05 T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/{vi,en}/03-chinh-sua-co-ban.md` (mục `#can-bang-trang`, `#phoi-sang-va-tone`, `#chi-tiet-quang-hoc`)
- **Mô tả:** i18n + tooltip 4 trường + guide: wb_mode, highlight_recovery, tone_method, texture_skin_protect, wb.picker, wb.preset.*, toast/lỗi.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (Content review)
- **Test trước:** `pnpm i18n:check`, TC-UNIT-PARAM-002 (mọi path P05 có key)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #33)

## T-P05-24 — Benchmark Tier A/B/C + e2e slider → frame + baseline
- **Refs:** spec §5, AC-P05-15, NFR-004
- **Depends:** T-P05-12, T-P05-18
- **Files:** `crates/literaw-gpu/benches/{tone,presence}.rs`, `bench/baselines/tone.json`, `crates/literaw-app/tests/slider_latency.rs`
- **Mô tả:** Benchmark Tier A/B/C + e2e slider → frame + baseline.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-TONE-001, -002 (p95 ≤ 16/33/60 ms), -003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-25 — Golden hồi quy G2/G6 + parity nightly (dgpu/igpu/software) + preview vs export
- **Refs:** AC-P05-09, AC-P05-14, TC-GOLD-TONE-006
- **Depends:** T-P05-09, T-P05-12, T-P05-14, T-P05-18, T-P05-19
- **Files:** `crates/literaw-golden/tests/tone_*.rs`, `.github/workflows/nightly.yml` (thêm job)
- **Mô tả:** Golden hồi quy G2/G6 + parity nightly (dgpu/igpu/software) + preview vs export.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-GOLD-TONE-006 (→ TC-GOLD-001…003), TC-INT-TONE-002, TC-INT-TONE-004, TC-INT-PIPE-011, -012, -019
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-26 — Spike S-P05-1/2 (timebox 1 ngày): guided vs LLF; tinh chỉnh c/s DRT + biên độ slider
- **Refs:** Q-P05-10, Q-P05-13, plan §15
- **Depends:** T-P05-02, T-P05-12, T-P05-14
- **Files:** `spikes/tone-tuning/**` (trên main, CHG-014), báo cáo vào `verification.md` §3
- **Mô tả:** Spike S-P05-1/2 (timebox 1 ngày): guided vs LLF; tinh chỉnh c/s DRT + biên độ slider.
- **Routing:** model=opus · effort=high · agent=spec-writer + reviewer (Imaging duyệt thẩm mỹ)
- **Test trước:** kịch bản đo (halo, thời gian, 20 ảnh G2 chấm mù 3 người); chỉ ghi số liệu, không chép đường cong sản phẩm khác
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P05-27 — CHG đề xuất (DRT vị trí, skin band TC, vib/sat N11; HL → N04 và `lerp_mired` đã áp qua CHG-003/-007) + Verification + RTM
- **Refs:** Q-P05-01, -02, -03, -09, -12, mọi AC-P05-*
- **Depends:** tất cả
- **Files:** `specs/changes/CHG-<n>-tone-pipeline-alignment.md`, `specs/features/SPEC-P05-wb-exposure-tone-presence/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** CHG đề xuất (DRT vị trí, skin band TC, vib/sat N11) + Verification + RTM. Đã xong: HL → N04 (CHG-003), `lerp_mired` (CHG-007).
- **Routing:** model=opus · effort=medium · agent=spec-writer + reviewer
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #57)
- **Chi phí agent (ghi sau):** tokens/thời gian

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-TONE-001…005, TC-UNIT-WB-001, TC-GOLD-TONE-001…006, TC-INT-TONE-001…004, TC-PERF-TONE-001…003. TC sửa nội dung: TC-UNIT-CURVE-010/015 (dải hue da theo Oklab — Q-P05-09).

## T-P05-CHG13-01 — Áp CHG-013 vào tài liệu tone pipeline và kế hoạch QA
- **Refs:** CHG-013
- **Depends:** T-P05-27, T-P04-CHG12-01
- **Files:** `docs/04-architecture/{02_IMAGE_PIPELINE,03_COLOR_SCIENCE}.md`, `docs/08-qa/*.md`
- **Mô tả:** áp đúng phần Delta của CHG-013.
- **Routing:** model=haiku · effort=low · agent=docs
- **Test trước:** n/a
- **DoD:** speclint 0 lỗi; mọi mục "Sau" trong CHG có mặt trong tài liệu đích, không đổi gì ngoài CHG.
- **Trạng thái:** Done (PR #269)
