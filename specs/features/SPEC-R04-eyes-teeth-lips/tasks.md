---
id: TASKS-R04
spec: SPEC-R04
status: Active
---
# Tasks — SPEC-R04 (Mắt, răng, môi)

Routing SDD §7.2: toán màu/WGSL/thống kê = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; test từ AC, fixture tổng hợp, i18n = Haiku; BAP, duyệt golden, hiệu chỉnh mặc định = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho GPU (Constitution 4.2); không log toạ độ/thống kê màu/đường dẫn; không ảnh người chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** M04 (`MaskSet` có `sclera`, `iris`, `teeth`, `lip_*`), M03 (`FaceSet`, IOD), P02 (A04→N15), chữ ký A04 của M04, FaceRef của P13, executor T-P11-19 và IPC T-R01-10. Các test toán bắt đầu với mask/mặt tổng hợp.

```mermaid
flowchart LR
  01-->02-->03
  03-->04
  03-->05
  04-->06
  05-->06
  06-->07-->08-->10
  06-->09-->10
```

## T-R04-01 — Kiểu tham số, schema, mặc định level, trần (contracts → code)
- **Refs:** REQ-R04-09, REQ-R04-12, REQ-R04-19, contracts/feature_types.rs, contracts/eye_mouth.schema.json
- **Depends:** T-P02-07, T-R01-01
- **Files:** `crates/literaw-retouch/src/features/{params,defaults,caps}.rs`, `crates/literaw-retouch/tests/feature_params.rs`, `tools/gen-contracts/` (đăng ký schema)
- **Mô tả:** Chuyển `EyeEnhanceParams`, `TeethWhitenParams`, `LipColorParams`, `FeatureMetrics`, `level_defaults`, `AUTO_CAP`, `caps::*` thành code (serde + schemars, bytemuck cho `FeatureUniforms`); sinh schema + TS; validate khoảng và `params` bắt buộc. Dùng lại phong bì N15 của P02 và `face_ref` P13; giữ trung tính khi tạo tay, dùng bảng §6.1 khi áp tự động.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FEAT-001 (round-trip serde; schema sinh = file contract; từ chối ngoài khoảng, thiếu params hoặc thiếu face_ref, mặt mới với bboxNorm null; giữ dạng legacy đọc được; sidecar v3 round-trip và History /retouch/layers; `level_defaults(2)` = (20/40/15, 25); `level_defaults(0)` = None)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #614)

## T-R04-02 — Thống kê vùng + Frangi + λ mống mắt (CPU tham chiếu) + spike
- **Refs:** REQ-R04-04, REQ-R04-05, REQ-R04-15, feature-color-math.md §2, §3.2, §3.3, plan §6
- **Depends:** T-R04-01
- **Files:** `crates/literaw-retouch/src/features/{stats,vessel}.rs`, `crates/literaw-retouch/tests/feature_stats.rs`, `crates/literaw-retouch/benches/feature_stats.rs`, `crates/literaw-testkit/tests/fixtures/syn_features/`
- **Mô tả:** ROI mắt/miệng giảm mẫu ≤ 512; median/MAD/p97 bằng histogram 4096 bin (tất định); Frangi 2 thang trên a; LUT λ ứng viên 101 giá trị; sinh SYN-EYE/TEETH/LIP tất định từ seed. Đo Frangi trên Tier C và nhiễu ISO 6400. Nếu cần đo lại đường V = 1; điều kiện phát hành ở plan §6.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FEAT-004 (quan hệ L*≈116·L−16 trên mẫu trung tính với Y/Y_n > 216/24389; đo Lab D50 cho hai mẫu sắc độ trong CHG-0090; thống kê tất định giữa 2 lần/2 số luồng; ROI thiếu/rỗng), TC-UNIT-EYE-004 (V > 0,5 trên mạch tổng hợp, < 0,2 trên nền)
- **DoD:**
  - [ ] Code + test xanh; bench prepare ≤ 30 ms CPU Tier B/mặt
  - [x] fmt, clippy -D warnings
  - [x] Báo cáo spike trong verification.md
- **Trạng thái:** Done (PR #630) — code và test xanh; bench prepare p95 ≤ 12,6 ms trên máy dev (Ryzen 9 9950X3D, WSL). Chưa đo CPU Tier B và Tier C nên ô DoD đầu còn để mở (xem verification.md §3)

## T-R04-03 — Lớp `eye_enhance` CPU (lòng trắng, mống mắt, mạch, detail)
- **Refs:** REQ-R04-01, REQ-R04-03, REQ-R04-04, REQ-R04-05, REQ-R04-06, REQ-R04-09, REQ-R04-11, feature-color-math.md §3.1–3.4, §3.7
- **Depends:** T-R04-02
- **Files:** `crates/literaw-retouch/src/features/{eye,gamut}.rs`, `crates/literaw-retouch/tests/feature_eye.rs`
- **Mô tả:** Công thức §3.1–3.4, soft-clip, sàn chroma, bảo vệ catchlight/đồng tử, kẹp 5×5, gamut map và kiểm giới hạn Lab D50 sau trộn; trả `cap_hits`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-EYE-001 (ΔL* đơn điệu, ≤ +12, L*₉₅ ≤ 92 trên lưới 11 × SYN; opacity trung gian; đầu vào vượt trần không bị làm sáng thêm), TC-UNIT-EYE-002 (sàn C*, catchlight bất biến), TC-UNIT-EYE-003 (mống mắt a,b bất biến, đồng tử bất biến, tương phản ≥ 0,85), TC-UNIT-EYE-005 (overshoot ≤ 0,005, năng lượng Laplacian vùng mi theo CHG-0094), TC-UNIT-FEAT-002 (identity từng tham số)
- **DoD:**
  - [x] Code + test xanh (proptest ≥ 2000 ca)
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #663)

## T-R04-04 — Lớp `teeth_whiten` CPU
- **Refs:** REQ-R04-07, REQ-R04-08, REQ-R04-09, feature-color-math.md §3.5
- **Depends:** T-R04-03
- **Files:** `crates/literaw-retouch/src/features/teeth.rs`, `crates/literaw-retouch/tests/feature_teeth.rs`
- **Mô tả:** Kiểm diện tích teeth/mouth_inner, cổng a* tương đối + erode, soft-clip, sàn b tương đối, không đổi b khi răng đã trung tính/xanh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-TEETH-001 (L*₉₅ ≤ 92, ΔL* ≤ +10, sàn b*, h_ab ∈ [60°;105°], lợi ΔE00 ≤ 1,0, răng xanh giữ b Oklab, diện tích < 5 % hoặc mask thiếu/tin cậy thấp → skip)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #649)

## T-R04-05 — Lớp `lip_color` CPU
- **Refs:** REQ-R04-10, REQ-R04-11, feature-color-math.md §3.6
- **Depends:** T-R04-03
- **Files:** `crates/literaw-retouch/src/features/lip.rs`, `crates/literaw-retouch/tests/feature_lip.rs`
- **Mô tả:** Chroma ×(1 + 0,4·s), Δh ±20°, gloss theo highlight cục bộ; giới hạn `lips_outer ⊕ 0,01·IOD`; gamut map.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIP-001 (đo chroma/hue riêng từng slider trên mẫu trong gamut; rò ≤ 1 %, không RGB âm ở pixel đã đổi, ΔL gloss ≤ 0,08)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #656)

## T-R04-06 — WGSL `features.wgsl` + parity + tích hợp N15 + tile
- **Refs:** REQ-R04-02, REQ-R04-15, REQ-R04-16, REQ-R04-17
- **Depends:** T-R04-04, T-R04-05, T-M04-06, T-M04-08, T-P11-19
- **Files:** `crates/literaw-gpu/shaders/retouch/features.wgsl`, `crates/literaw-gpu/src/nodes/{retouch_features,mod}.rs`, `crates/literaw-core/src/graph/{develop,mod}.rs`, `crates/literaw-gpu/tests/features_parity.rs`, `crates/literaw-retouch/benches/features_gpu.rs`
- **Mô tả:** Một pass/mặt trên ROI; uniforms 64 B; halo đủ bộ lọc; executor chung N15 sau `skin_tone`, A04 R8; giới hạn lớp theo ROI chung; tile vs full; parity với CPU trên 3 adapter-class (WARP/llvmpipe CI).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-FEAT-003 (GPU vs CPU p99 ≤ 2e-4; bit-identical 2 lần), TC-INT-FEAT-001 (2 mặt, face_ref; tile vs full ≤ 0,1), TC-PERF-FEAT-001 (≤ 2 ms/mặt Tier B)
- **DoD:**
  - [ ] Code + test xanh; bench trong budget §5
  - [x] fmt, clippy -D warnings; `size_of::<FeatureUniforms>() == 64`
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #679) — code và test xanh trên llvmpipe. Chưa đo Tier B, WARP và GPU phần cứng nên ô DoD đầu còn để mở; ứng dụng gọi R04 trong T-R04-11 (xem verification.md §6)

## T-R04-07 — IPC: `ret_apply_auto` (phần R04), `ret_layer_upsert`, `ret_get_metrics` + FeatureMetrics
- **Refs:** REQ-R04-07, REQ-R04-12, REQ-R04-13, REQ-R04-14, REQ-R04-21, feature-color-math.md §6, §7
- **Depends:** T-R04-06, T-R01-10, T-R06-05
- **Files:** `crates/literaw-app/src/ipc/{retouch_skin,version}.rs`, `crates/literaw-app/src/session/`, `crates/literaw-retouch/src/features/metrics.rs`, `crates/literaw-app/tests/retouch_features_ipc.rs`, `tools/gen-contracts/`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` (sinh), `ui/src/lib/ipc/{bindings.ts,client.ts,bootstrap.test.ts}`
- **Mô tả:** Dùng level wire R01, `GuardrailEngine::limit` và History nguyên tử; notice theo lớp/mặt; `FeatureMetrics` debounce 150 ms trên crop 384, gắn phiên bản. Tăng minor IPC và sinh hợp đồng F04; không log dữ liệu nhạy cảm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FEAT-002 (skip/info theo lớp, lỗi validate giữ History, case mask răng thấp không đổi ảnh), TC-INT-FEAT-003 (bảng §6.1, không lip_color, limit được gọi, thay thế auto:true), TC-INT-FEAT-004 (metrics đúng phiên bản và null khi thiếu vùng, cap_hits, đủ trường cho G-12), TC-INT-FEAT-005 (0 byte mạng, log sạch)
- **DoD:**
  - [ ] Code + test xanh; contract TS↔Rust sinh lại sạch
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #755)

## T-R04-08 — UI `FeaturesPanel.svelte` + i18n vi/en + tooltip
- **Refs:** REQ-R04-19, REQ-R04-20, spec §6
- **Depends:** T-R04-07, T-M03-11, T-F05-17, T-U04-07, T-U04-13
- **Files:** `ui/src/lib/panels/retouch/{FeaturesPanel.svelte,FeaturesPanel.test.ts}`, `ui/e2e/retouch/features.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/07-tao-dang-khuon-mat-va-co-the.md`, catalog help và i18n sinh
- **Mô tả:** Slider 3 nhóm (Mắt / Răng / Môi) theo mặt đang chọn; thông báo info; trước/sau và tắt lớp. Tách bão hòa/hue, dùng tooltip và guide theo §6.2 (vi trước, en cùng PR).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-FEAT-002 (4 trường key, tooltip ≤ 80 ký tự, bàn phím, aria-label NVDA)
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [ ] Không chuỗi hardcode (lint)
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #766)

## T-R04-09 — Golden G3/SYN + bias Monk (báo cáo)
- **Refs:** REQ-R04-15, REQ-R04-16, REQ-R04-18, AC-R04-12, AC-R04-14
- **Depends:** T-R04-06, T-M04-15
- **Files:** `crates/literaw-testkit/tests/{features_golden,features_monk}.rs`, `crates/literaw-testkit/tests/fixtures/syn_features/`, `docs/08-qa/reports/monk-r04.md`
- **Mô tả:** Golden level 1–3 (người duyệt Color Scientist — Constitution 4.4); bộ mắt đỏ/cười; báo cáo bias 4 nhóm Monk với CI95 bootstrap, "không đủ dữ liệu" khi n < 30 số đo hợp lệ/nhóm/chỉ số. Chạy trên đường vesselness được chọn cho phát hành.
- **Routing:** model=haiku · effort=medium · agent=test-writer (golden do human duyệt)
- **Test trước:** TC-GOLD-FEAT-001, TC-GOLD-FEAT-002, TC-GOLD-FEAT-003, TC-GOLD-EYE-001 (trần, catchlight/đồng tử, mạch đỏ và detail), TC-GOLD-TEETH-001, TC-GOLD-LIP-001
- **DoD:**
  - [ ] Golden mới qua PR riêng, có người duyệt
  - [ ] Báo cáo bias trong verification.md
- **Trạng thái:** Todo

## T-R04-10 — BAP + red-flag checklist + hiệu chỉnh mặc định
- **Refs:** REQ-R04-18, AC-R04-14, spec §6.1, Q3
- **Depends:** T-R04-08, T-R04-09
- **Files:** `docs/08-qa/reports/bap-r04.md` (báo cáo)
- **Mô tả:** Chạy BAP §4.3 (biến thể mặc định / ×1,5 / tham chiếu retoucher) + checklist "mắt đèn pin, răng trắng xanh"; ghi kết quả và đề xuất CHG nếu cần chỉnh `level_defaults`/`AUTO_CAP`.
- **Routing:** model=human · effort=high · agent=Trend Curator + UX + QA
- **Test trước:** TC-E2E-FEAT-001 (panel ≥ 30 người, tiêu chí Concept §4.3)
- **DoD:**
  - [ ] Báo cáo BAP theo nhóm Monk
  - [ ] Ghi kết quả gate và liên kết golden được duyệt
- **Trạng thái:** Todo

## T-R04-11 — Chạy các lớp mắt, răng và môi trong N15
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P11-17, REQ-P11-18, contracts/feature_types.rs, contracts/feature-color-math.md
- **Depends:** T-R03-13, T-R04-05, T-R04-06, T-R04-07
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/retouch/**}`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối các lớp R04 đã có vào N15. Resolve face_ref, landmark và plane đúng vùng, dùng apply_prepared ở mắt với vesselness cùng ROI, giữ xử lý confidence thấp, bảo vệ catchlight/đồng tử và caps của từng lớp. Dùng cùng dữ liệu chuẩn bị khi xuất ảnh đã đóng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FEAT-001, TC-GOLD-EYE-001, TC-GOLD-TEETH-001, TC-GOLD-LIP-001 và TC-INT-PIPE-010 qua executor preview + export. Đo thay đổi cho mỗi lớp trên hai mặt và biên tile, ca confidence răng thấp giữ nguyên; so preview/export qua cùng snapshot có các lớp R01–R03.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Todo
