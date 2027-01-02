---
id: TASKS-R01
spec: SPEC-R01
status: Active
approval_status: Approved
---
# Tasks — SPEC-R01 (Làm mịn da)

Routing SDD §7.2: toán ảnh/WGSL/thống kê = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; test từ AC, fixture, i18n = Haiku; BAP, duyệt golden, hiệu chỉnh mặc định = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho kernel GPU (Constitution 4.2); không log toạ độ mặt/thống kê màu da/đường dẫn; không ảnh người chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. Dùng mask/face giả để kiểm thuật toán trước khi nối graph và IPC. Các phụ thuộc triển khai liên spec nằm ở từng task.

```mermaid
flowchart LR
  01-->02-->03
  02-->04-->05
  02-->06
  04-->08
  05-->08
  06-->08
  03-->09
  07-->09
  08-->09-->10-->11
  06-->07
  10-->12
  09-->12-->13
```

## T-R01-01 — Kiểu tham số, schema lớp, mặc định level (contracts → code)
- **Refs:** REQ-R01-07, REQ-R01-08, REQ-R01-23, contracts/skin_types.rs, contracts/skin_smooth.schema.json
- **Depends:** T-P13-CHG6-01
- **Files:** `crates/literaw-retouch/src/skin/{params,defaults}.rs`, `crates/literaw-retouch/tests/skin_params.rs`, `tools/gen-contracts/src/`, `specs/features/SPEC-R01-skin-smoothing/contracts/skin_smooth.schema.json` (sinh)
- **Mô tả:** Định nghĩa kiểu Rust, defaults, range và schema R01 bổ sung envelope P02/P13. Adapter nhận bí danh sau migration P13 và giữ ngữ nghĩa plan §5. Kiểu IPC/TS sinh ở T-R01-10.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-008 (round-trip, schema sinh khớp, 0–100 và bước bán kính, `face_ref` bắt buộc với AI da, `level_defaults(2, Some(45))` → 35, fixture legacy đọc hiệu lực 45/65 và không đổi dữ liệu)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #520)

## T-R01-02 — Gaussian chuẩn hóa có mặt nạ + phân rã dải (CPU tham chiếu) + spike sai số
- **Refs:** REQ-R01-02, REQ-R01-16, skin-common.md §3–4, plan §6, CHG-0079
- **Depends:** T-R01-01, T-P04-05
- **Files:** `crates/literaw-retouch/src/skin/{gauss,bands,stats}.rs`, `crates/literaw-retouch/tests/skin_bands.rs`, `crates/literaw-retouch/benches/skin_bands.rs`, `crates/literaw-testkit/tests/fixtures/syn_skin/`
- **Mô tả:** Gaussian chuẩn hóa có mặt nạ: B0 hữu hạn ở mọi σ; dải thô CPU hữu hạn với σ ≤ 4, IIR Van Vliet–Young–Verbeek (1998) bậc 4 với q khớp phương sai khi σ > 4. Phân rã P/T/M/C, MAD bằng histogram 4096 bin, ROI mặt giảm mẫu; sinh SYN-SKIN tất định. Đo hai chỉ số sai số IIR, gồm σ = 200 px.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-001 (tổng dải = L ≤ 1e-6; năng lượng dải theo đa phân giải ≤ 3 %), TC-UNIT-SKIN-002 (đổi giá trị ngoài giá đỡ → B trong da đổi ≤ 1e-5; sai khác năng lượng và năng lượng phần dư của IIR so với Gauss chuẩn đều ≤ 1 %)
- **DoD:**
  - [ ] Code + test xanh; bench ROI 1024² ≤ 60 ms CPU Tier B
  - [ ] fmt, clippy -D warnings
  - [ ] Báo cáo spike trong verification.md
- **Trạng thái:** Done (PR #540)

## T-R01-03 — TRS + SkinMetrics (thang 384, ROI má)
- **Refs:** REQ-R01-10, REQ-R01-11, skin-common.md §5, Q1
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/metrics.rs`, `crates/literaw-retouch/tests/skin_metrics.rs`
- **Mô tả:** Crop mặt theo tầng pyramid có W_f ≥ 384, resample Lanczos2, đa giác má từ landmark, TRS, entropy_ratio, chroma_var_ratio, uneven_reduction, mean_dl, mean_dlab, cờ `trs_reliable`. Áp DEC-071/088: thang 384 px, bỏ số đo không tin cậy khỏi gate, mức 0 identity.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-006 (SYN: nhân P với 0,5 → TRS = 0,50 ± 0,01; cùng ảnh ở 3 mức zoom → lệch ≤ 0,01; W_f < 384 → reliable = false)
- **DoD:**
  - [ ] Code + test xanh; ≤ 20 ms CPU mỗi mặt
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #548)

## T-R01-04 — Chế độ A (High-pass) + Giữ kết cấu (CPU)
- **Refs:** REQ-R01-01, REQ-R01-03, REQ-R01-04, AC-R01-01, AC-R01-03, AC-R01-04, IMP-RET-001, CHG-0082
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/smooth.rs`, `crates/literaw-retouch/tests/skin_mode_a.rs`
- **Mô tả:** ΔL_A với cổng ngoại lai, g_P, ghi pixel identity-tuyệt-đối; giữ a, b.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-RET-001 (mask 0 → bit-identical; giữ a, b), TC-UNIT-RET-002 (amount 0 → bit-identical; texture 100 → số hạng P bằng 0 tuyệt đối trước khi tái hợp), TC-UNIT-SKIN-003 (TRS trên SYN-SKIN đơn điệu lưới 11×11; texture 100 → TRS ≥ 0,88, texture 70 → TRS ≥ 0,62 ở mọi amount), TC-UNIT-SKIN-004 (trước tái hợp với s = 1 và cổng mở: số hạng T = −0,85·T, M = C = 0, sai số ≤ 1e-6; đầu ra với amount = texture = 100: năng lượng T giảm ≥ 55 %, M đổi ≤ 15 %, C đổi ≤ 2 %, đốm 8σ̂_T còn ≥ 60 % biên độ)
- **DoD:**
  - [ ] Code + test xanh (proptest identity/đơn điệu)
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #549)

## T-R01-05 — Chế độ B (Tách tần số) (CPU)
- **Refs:** REQ-R01-05, REQ-R01-07, AC-R01-04, IMP-RET-002
- **Depends:** T-R01-04
- **Files:** `crates/literaw-retouch/src/skin/smooth.rs`, `crates/literaw-retouch/tests/skin_mode_b.rs`
- **Mô tả:** ΔL_B (w_low, w_high, fs_radius), cổng ngoại lai dải M; kết hợp với C theo REQ-R01-07.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-005 (w_low=1: M giảm 70–78 %, T ≤ 2 %, C ≤ 1 %; fs_radius 0,5/2,0 dời năng lượng dải đúng chiều)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #575)

## T-R01-06 — Chế độ C (Neutral-gray D&B tự động) + lớp quan sát (CPU)
- **Refs:** REQ-R01-06, REQ-R01-19, REQ-R01-21, AC-R01-05, AC-R01-14, IMP-RET-003
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/dnb.rs`, `crates/literaw-retouch/tests/skin_mode_c.rs`
- **Mô tả:** R, D_eff, σ̂_D, ψ, dodge/burn, trung hòa trung bình, làm mượt, kẹp tương đối, w_t; hàm `observe_view` cho FR-096.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DB-001 (|ΔL̄| ≤ 0,005; |G_s| ≤ min(0,12; 0,25·B1); D_eff dưới 0,4σ̂ → H trước khử trung bình ≈ 0; observe V theo công thức ± 1/255)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #578)

## T-R01-07 — Lớp D&B bằng tay `dnb_manual`
- **Refs:** REQ-R01-18, AC-R01-13, Q8
- **Depends:** T-R01-06, T-M01-02, T-M01-05
- **Files:** `crates/literaw-retouch/src/skin/manual.rs`, `crates/literaw-core/src/nodes/retouch/manual.rs`, `crates/literaw-testkit/tests/skin_dnb_manual.rs`
- **Mô tả:** Core chuyển nét R01 sang `Stroke` M01 trong khung O; dùng codec `lrs1`, dab và footprint M01. Tích lũy có dấu, kẹp ±0,15, nhân w_t và mask `skin_only`; ghi một bước mỗi nét ở T-R01-10.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-DB-002 (20 nét chồng: |G_m| ≤ 0,15, bước kề ≤ 0,005; skin_only → ngoài da bit-identical)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #593)

## T-R01-08 — Kernel WGSL (NG Gauss, A/B/C, recombine) + parity CPU
- **Refs:** REQ-R01-15, REQ-R01-16, AC-R01-11
- **Depends:** T-R01-04, T-R01-05, T-R01-06
- **Files:** `crates/literaw-gpu/shaders/retouch/{ng_gauss,skin_smooth,dnb}.wgsl`, `crates/literaw-gpu/src/nodes/retouch_skin.rs`, `crates/literaw-gpu/tests/skin_parity.rs`
- **Mô tả:** Dải thô: thử tháp Gauss chuẩn hóa (vec2 num/den), chốt độ sâu giảm mẫu theo cả hai ngưỡng ≤ 1 % trên nhiều pha xung (CHG-0079). Dải mịn B0: Gaussian hữu hạn, tile với halo ≥ ⌈3σ_P⌉. Uniforms ghép 64 B; đo parity trên dữ liệu cố định.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-SKIN-007 (GPU vs CPU |ΔL| p99 ≤ 2e-4 trên 3 adapter-class; 2 lần chạy bit-identical; size_of uniforms = 64)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget §5 (phần R01 ≤ 8 ms Tier B)
- **Trạng thái:** Done (PR #589)

## T-R01-09 — Tích hợp N15: ROI mặt, cache dải thô, mask_at, tile export, đa mặt
- **Refs:** REQ-R01-13, REQ-R01-14, REQ-R01-15, AC-R01-09, AC-R01-10
- **Depends:** T-R01-03, T-R01-07, T-R01-08, T-P02-18, T-M04-09, T-P11-11, T-P11-13
- **Files:** `crates/literaw-core/src/nodes/retouch/{mod,skin}.rs`, `crates/literaw-core/tests/retouch_skin_node.rs`
- **Mô tả:** Executor N15 dùng N14 + A04, thứ tự DEC-074, khóa ROI chuẩn theo skin-common §4. Mặt nhỏ bỏ qua; mặt có mask tin cậy thấp chỉ bỏ qua ở tự động. Nối mask cọ, `scale_fallback`, nhánh đo TRS và dữ liệu grayscale. Test cache hit khi đổi cường độ và miss khi đổi trường hình dạng.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (review Opus)
- **Test trước:** TC-INT-SKIN-004 (lý do bỏ qua, mask cọ), TC-INT-SKIN-005 (khóa cache, tile vs full ΔE00 max ≤ 0,1; preview vs export p95 ≤ 1,0; không quầng biên)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget
- **Trạng thái:** Done (PR #708)

## T-R01-10 — IPC retouch da, History, lớp quan sát và fallback tương thích
- **Refs:** REQ-R01-08, REQ-R01-11, REQ-R01-12, REQ-R01-20, AC-R01-06, AC-R01-07, AC-R01-08, AC-R01-15, contracts/ipc-retouch-skin.md
- **Depends:** T-R01-09, T-M03-10, T-F04-04, T-F04-09, T-P13-10, T-P13-11
- **Files:** `crates/literaw-app/src/ipc/{mod,retouch_skin,version}.rs`, `crates/literaw-app/src/session/`, `crates/literaw-app/{build.rs,capabilities/main.json,permissions/autogenerated/}`, `crates/literaw-app/tests/retouch_skin_ipc.rs`, `tools/gen-contracts/`, `ui/src/lib/ipc/{bindings.ts,client.ts,bootstrap.test.ts}`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` (sinh), fixtures API version liên quan
- **Mô tả:** Thực hiện `ipc-retouch-skin.md` trên edit session hiện có, ghi patch nguyên tử, mỗi nét một History entry. Ánh xạ level/ngữ cảnh, bỏ qua theo mặt, số đo phiên bản hiện tại, lớp quan sát chỉ viewer và fallback freqsep đọc từ sidecar. Đăng ký Tauri/ACL, đồng bộ API_VERSION, UI_API_VERSION và SNAPSHOT, sinh bindings theo F04 và chạy capability-audit.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-001 (mặc định, apply/delete tự động giữ lớp tay), TC-INT-SKIN-002 (metrics đúng phiên bản), TC-INT-SKIN-003 (khôi phục kết cấu qua một bước History), TC-INT-SKIN-006 (sidecar AI fallback giữ mode, upsert mới bị từ chối); kiểm allowlist F04
- **DoD:**
  - [x] Code + test xanh; bindings sinh khớp
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #718)

## T-R01-11 — UI panel Da (Svelte 5) + i18n vi/en + tooltip + a11y
- **Refs:** REQ-R01-19, REQ-R01-24, AC-R01-14, AC-R01-18, Q7
- **Depends:** T-R01-10, T-F05-17, T-U04-07
- **Files:** `ui/src/lib/panels/retouch/{SkinPanel.svelte,SkinPanel.test.ts}`, `ui/e2e/retouch/skin.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/06-retouch-da.md`, catalog/i18n sinh
- **Mô tả:** Chọn level/chế độ, slider, lớp quan sát grayscale, D&B tay; dùng FacePicker và so sánh U04. Đổi nhãn, tooltip và guide vi/en theo Q7, thêm key §6.2 và nhãn History, hiển thị thông báo skip/fallback qua i18n.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui; i18n: model=haiku · effort=low · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** TC-E2E-SKIN-002 (key đủ 4 trường, ≤ 80 ký tự, Tab/mũi tên, aria-label), TC-E2E-DB-001, TC-E2E-DB-002
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [ ] i18n vi+en, tooltip key
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #728)

## T-R01-12 — Golden + benchmark + riêng tư
- **Refs:** AC-R01-01…12, AC-R01-14, AC-R01-15, AC-R01-19
- **Depends:** T-R01-09, T-R01-10
- **Files:** `crates/literaw-testkit/tests/skin.rs`, `testdata/golden/skin/` (PR riêng, người duyệt), `crates/literaw-retouch/benches/skin_e2e.rs`
- **Mô tả:** Golden G3/SYN-SKIN với mask cố định: mức 0–3, từng chế độ, identity và giữ dải, khôi phục kết cấu, viền mask, viewer xám và fallback AI. Bench theo spec §5, tách A khỏi B+C; kiểm mạng 0 byte và log sạch.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: Imaging/Color Scientist duyệt golden
- **Test trước:** TC-GOLD-SKIN-001, TC-GOLD-SKIN-002, TC-GOLD-SKIN-003, TC-GOLD-DB-001, TC-PERF-SKIN-001, TC-PERF-SKIN-002, TC-PERF-SKIN-003, TC-PERF-SKIN-004, TC-INT-SKIN-007
- **DoD:**
  - [ ] Golden được người duyệt (không regenerate để ép xanh)
  - [ ] Benchmark trong budget
- **Trạng thái:** Partial (PR #731) — golden SYN-SKIN chờ người duyệt, G3 chưa có, phần kiểm công thức V của TC-GOLD-DB-001 bị `#[ignore]` (cache f16 lệch 0,0045 > 1/255)

## T-R01-13 — Đánh giá công bằng Monk + BAP
- **Refs:** REQ-R01-09, REQ-R01-21, REQ-R01-22, AC-R01-16, AC-R01-17, skin-common.md §7, Q5
- **Depends:** T-R01-12
- **Files:** `tools/beauty-eval/src/skin_bias.rs`, `reports/bias-r01-<date>.md`, `specs/features/SPEC-R01-skin-smoothing/verification.md`
- **Mô tả:** Tính TRS/uneven_reduction/ΔL̄/Δh theo 4 nhóm Monk + CI95 bootstrap; tổ chức BAP (≥ 30 người xem, mù, màn hiệu chuẩn). Đủ ≥ 30 mặt có số đo hợp lệ và release mỗi nhóm; thiếu mẫu ghi gate chưa đạt.
- **Routing:** model=sonnet · effort=low · agent=test-writer (script); human: QA + Trend Curator + UX chạy BAP
- **Test trước:** TC-GOLD-SKIN-004, TC-E2E-SKIN-001
- **DoD:**
  - [ ] Báo cáo bias + BAP đính kèm verification.md
  - [ ] Nhóm thiếu dữ liệu ghi rõ, không coi là đạt
- **Trạng thái:** Done (PR #748)

## Hoãn sau v1

Khung backend AI trong bản Draft, cờ năng lực và mock bật UI; chỉ giữ tương thích đọc trong T-R01-10. Phạm vi hoãn còn có FR-095, mịn thân/cổ, Contrast Curve và sắp xếp lại lớp (spec §2).

## T-R01-14 — Cấp dữ liệu retouch cho N15 và chạy các lớp làm mịn da
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P11-17, REQ-P11-18, contracts/skin_types.rs, contracts/skin-common.md
- **Depends:** T-M06-16, T-R01-09, T-R01-10, T-M03-08, T-M03-10, T-M04-09
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/retouch/**}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-app/src/ipc/retouch_faces.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối điểm chạy N15 từ T-R01-09 vào executor, cấp lớp có thứ tự, FaceSet, MaskSet và guide/mapping theo cùng ảnh. Dùng cùng cách resolve face_ref, ROI/IOD, plane da/bảo vệ và dải đã chuẩn bị cho preview và export từ sidecar. Gắn skin_smooth A/B/C và dnb_manual đúng thứ tự của hợp đồng, giữ blend D&B ở bước tái hợp khi đi với A/B.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-004, TC-INT-SKIN-005 và TC-INT-PIPE-010 qua executor preview + export. Hai mặt, từng mode A/B/C và nét dnb_manual có mask cọ, lớp chồng qua biên tile, đổi strength rồi mở lại sidecar. Đo vùng sửa và mặt còn lại, giữ ngưỡng TRS và preview/export/tile của R01.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #733)
