---
id: TASKS-R05
spec: SPEC-R05
status: Draft
---
# Tasks — SPEC-R05 (Liquify theo khuôn mặt)

Routing SDD §7.2: toán warp/MLS/WGSL = Sonnet high (Opus nếu fail 2 lần); spike so sánh thuật toán = Opus high; IPC/sidecar/UI = Sonnet medium; test từ AC, fixture tổng hợp, i18n = Haiku; BAP, duyệt golden, ngưỡng = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f64/f32 là tham chiếu cho GPU (Constitution 4.2); không log landmark/toạ độ/đường dẫn; không ảnh người chưa release; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** M03 (`FaceSet`, vùng landmark), P10 (`GeomMap`), M04/M05 (mask `person`), P02 (N15), CHG-002/CHG-006 (sidecar) — làm trước với landmark từ canonical model.

```mermaid
flowchart LR
  01-->03
  02-->03
  03-->04
  03-->05
  03-->06
  04-->07
  05-->07
  06-->07
  07-->08-->09
  07-->10
  08-->11
  09-->11
```

## T-R05-01 — Kiểu tham số, schema, trần (contracts → code)
- **Refs:** REQ-R05-01, REQ-R05-04, REQ-R05-17, contracts/liquify_types.rs, contracts/liquify.schema.json
- **Depends:** —
- **Files:** `crates/literaw-retouch/src/liquify/{params,caps}.rs`, `crates/literaw-retouch/tests/liquify_params.rs`, `tools/gen-contracts/`
- **Mô tả:** `LiquifyFaceParams`, `LiquifyManualParams`, `LiquifyMetrics`, `Caps`, `abs_caps`, `LEVEL_CAPS` (serde + schemars; bytemuck `WarpUniforms`); schema + TS; validate khoảng, `face_ref` bắt buộc, kích thước `data`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-001 (round-trip; schema sinh = contract; ngoài khoảng/thiếu face_ref/`data` > 1 MiB bị từ chối; không trường landmark)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-02 — Spike: MLS similarity vs rigid vs TPS, mật độ lưới, ε
- **Refs:** REQ-R05-05, REQ-R05-06, plan §6, Q9
- **Depends:** —
- **Files:** `spikes/r05-mls/` (nhánh `spike/r05-mls`, không merge), `specs/features/SPEC-R05-face-liquify/verification.md` (chỉ mục báo cáo spike)
- **Mô tả:** So sánh trên 30 mặt canonical/SYN + 10 ảnh release: năng lượng uốn trường, gợn giữa neo, ảnh lưới, thời gian; đề xuất mode/lưới/ε. Time-box 2 ngày.
- **Routing:** model=opus · effort=high · agent=spec-writer (Sonnet hiện thực mã spike)
- **Test trước:** — (spike; kết quả là báo cáo + đề xuất hằng số)
- **DoD:**
  - [ ] Báo cáo trong verification.md §3
  - [ ] Đề xuất hằng số được Imaging Lead duyệt
- **Trạng thái:** Todo

## T-R05-03 — Hệ mặt, landmark phái sinh, mô hình 9 slider, MLS ngược + falloff (CPU)
- **Refs:** REQ-R05-02, REQ-R05-03, REQ-R05-04, REQ-R05-05, warp-math.md §1–2, liquify-models.md §2–3
- **Depends:** T-R05-01, T-R05-02
- **Files:** `crates/literaw-retouch/src/liquify/{frame,models,mls,field}.rs`, `crates/literaw-retouch/tests/liquify_mls.rs`, `crates/literaw-golden/fixtures/syn_face/`
- **Mô tả:** Hệ mặt + GeomMap⁻¹; quy tắc landmark phái sinh; `d_i(t)` theo bảng; neo tự động + elip; MLS similarity/rigid ngược f64 trên lưới 65²; falloff; MLS thuận cho landmark.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-002 (hệ mặt roll/GeomMap; tập điểm đúng; tuyến tính), TC-UNIT-LIQ-003 (trần ±5 % trên 50 mặt canonical biến thể), TC-UNIT-LIQ-004 (d = 0 ⇒ u ≡ 0; falloff C¹ tại r = 1)
- **DoD:**
  - [ ] Code + test xanh; bench giải lưới ≤ 3 ms CPU Tier B
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-04 — Chống gập (Jacobian), Procrustes id_drift, λ, scale_to_caps + spike ngưỡng nhận diện
- **Refs:** REQ-R05-07, REQ-R05-08, REQ-R05-10, warp-math.md §4–5, liquify-models.md §5, Q2
- **Depends:** T-R05-03
- **Files:** `crates/literaw-retouch/src/liquify/{fold,identity,caps}.rs`, `crates/literaw-retouch/tests/liquify_guard.rs`
- **Mô tả:** det J trên lưới; λ_fold, λ_id (nhị phân); `asym_pct`; `scale_to_caps` dạng đóng + kiểm; spike 1 ngày tương quan id_drift ↔ embedding (QA lab) cho đề xuất ngưỡng.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-006 (tổ hợp cực đoan ⇒ det J ∈ [0,25;4], limited ∋ fold), TC-UNIT-LIQ-007 (id_drift ≤ 0,05; bất biến similarity ≤ 1e-4), TC-UNIT-LIQ-008 (scale_to_caps tối đại, tham số trunc về 0)
- **DoD:**
  - [ ] Code + test xanh (proptest ≥ 1000 tổ hợp)
  - [ ] fmt, clippy -D warnings
  - [ ] Báo cáo spike ngưỡng trong verification.md
- **Trạng thái:** Todo

## T-R05-05 — Đoạn thẳng nền: phát hiện, độ cong, protect_lines
- **Refs:** REQ-R05-12, REQ-R05-13, REQ-R05-14, warp-math.md §7
- **Depends:** T-R05-03
- **Files:** `crates/literaw-retouch/src/liquify/lines.rs`, `crates/literaw-retouch/tests/liquify_lines.rs`, `crates/literaw-golden/fixtures/syn_lines/`
- **Mô tả:** Canny + Hough xác suất (tự hiện thực hoặc crate license cho phép sau `cargo deny check`; không mã LSD AGPL), loại `person`, gộp cộng tuyến, cache theo ảnh; bend qua MLS thuận; ω và nhân trường.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-009 (SYN-LINES: bend > 2 px khi tắt, ≤ 1 px khi bật; đường trên người bị loại; phát hiện ≤ 40 ms)
- **DoD:**
  - [ ] Code + test xanh; `cargo deny check` nếu thêm crate
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-06 — Liquify tay: lưới U_m, dab, codec, giới hạn
- **Refs:** REQ-R05-16, REQ-R05-17, REQ-R05-18, warp-math.md §6
- **Depends:** T-R05-03
- **Files:** `crates/literaw-retouch/src/liquify/manual.rs`, `crates/literaw-retouch/tests/liquify_manual.rs`
- **Mô tả:** Push/Pucker/Bloat/Reconstruct trên U_m; kẹp biên độ; kiểm Jacobian cục bộ mỗi dab; codec f16q64+zstd+base64url (≤ 1 MiB, cảnh báo 0,75); kết hợp `b_faces ∘ b_manual`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-010 (round-trip ≤ 1/64 px; Reconstruct giảm ≥ 95 %; kẹp; det J)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-07 — WGSL warp (B-spline + Lanczos2 chống ringing) + dab GPU + N15 + tile + parity
- **Refs:** REQ-R05-06, REQ-R05-18, REQ-R05-19, REQ-R05-20, REQ-R05-21
- **Depends:** T-R05-04, T-R05-05, T-R05-06
- **Files:** `crates/literaw-gpu/src/kernels/warp/{warp.wgsl,manual_dab.wgsl,mod.rs}`, `crates/literaw-core/src/nodes/retouch/liquify.rs`, `crates/literaw-gpu/tests/warp_parity.rs`, `crates/literaw-retouch/benches/liquify.rs`
- **Mô tả:** Prefilter B-spline (CPU), shader lấy mẫu; danh sách mặt theo tile; halo; R05 cuối N15; parity CPU/GPU 3 adapter-class; khả nghịch.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-LIQ-005 (24MP vs 61MP ≤ 0,2 điểm %; gradient không nhảy), TC-UNIT-LIQ-011 (trường GPU ≤ 0,02 px; khả nghịch ≤ 0,3 px; bit-identical), TC-PERF-LIQ-001, TC-PERF-LIQ-002
- **DoD:**
  - [ ] Code + test xanh; bench trong budget §5
  - [ ] fmt, clippy -D warnings; `size_of::<WarpUniforms>() == 48`
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-08 — Số đo + IPC (`ret_layer_upsert`, `ret_get_metrics`, `ret_liquify_brush`), không auto, xác nhận preset/sync, riêng tư
- **Refs:** REQ-R05-09, REQ-R05-11, REQ-R05-15, REQ-R05-23, REQ-R05-26
- **Depends:** T-R05-07
- **Files:** `crates/literaw-retouch/src/liquify/metrics.rs`, `src-tauri/src/commands/retouch.rs`, `src-tauri/src/commands/liquify_brush.rs`, `src-tauri/tests/retouch_liquify_ipc.rs`
- **Mô tả:** `LiquifyMetrics` đầy đủ; `ret_apply_auto` bỏ qua liquify; cờ `requires_confirmation` cho lớp liquify đến từ preset/sync (L01/U08 gọi); mặt không hợp lệ/unbound; embedding tùy chọn (trait, mock); log chỉ số lượng/thời gian.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIQ-001 (sidecar/log/mạng), TC-INT-LIQ-002 (metrics + scale_to_caps qua R06 mock), TC-INT-LIQ-003 (auto không tạo; xác nhận), TC-INT-LIQ-004 (mặt không hợp lệ/unbound), TC-INT-LIQ-006 (embedding tùy chọn, không lưu)
- **DoD:**
  - [ ] Code + test xanh; contract TS↔Rust sạch
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-09 — UI `LiquifyPanel.svelte` + brush + overlay + i18n vi/en
- **Refs:** REQ-R05-11, REQ-R05-16, REQ-R05-22, REQ-R05-25, spec §6
- **Depends:** T-R05-08
- **Files:** `ui/src/lib/panels/retouch/LiquifyPanel.svelte`, `ui/src/lib/panels/retouch/LiquifyPanel.test.ts`, `ui/src/lib/viewer/LandmarkOverlay.svelte`, `ui/src/lib/dialogs/ConfirmFaceChange.svelte`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** 9 slider theo mặt chọn, vạch trần ngữ cảnh + "lực cản", nhãn "đã giới hạn" (giá trị hiệu lực), đặt lại; brush 4 chế độ + kích thước/áp lực; overlay; hộp thoại xác nhận; key mới §6.2.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-LIQ-002 (xác nhận preset/sync), TC-E2E-LIQ-003 (60 FPS, undo từng nét), TC-E2E-LIQ-004 (overlay), TC-E2E-LIQ-006 (i18n/a11y)
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm e2e` (phần liên quan), `pnpm i18n:check` xanh
  - [ ] Không chuỗi hardcode
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R05-10 — Golden (trần, đường nền, warp, tile) + bias Monk
- **Refs:** REQ-R05-04, REQ-R05-13, REQ-R05-19, REQ-R05-20, REQ-R05-24
- **Depends:** T-R05-07
- **Files:** `crates/literaw-golden/tests/liquify.rs`, `crates/literaw-golden/bias/liquify_monk.rs`, `crates/literaw-golden/recipes/R11_liquify.yaml`
- **Mô tả:** Golden 50 mặt (trần), G3 nền kiến trúc (recall đoạn ≥ 0,9), G3 warp level 3, tile vs full; báo cáo bias 4 nhóm Monk (CI95, "không đủ dữ liệu" khi n < 30). Golden mới qua PR riêng, người duyệt.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-LIQ-001, TC-GOLD-LIQ-002, TC-GOLD-LIQ-003, TC-GOLD-LIQ-004, TC-GOLD-LIQ-005, TC-INT-LIQ-005, TC-E2E-LIQ-001
- **DoD:**
  - [ ] Golden duyệt bởi Imaging Lead
  - [ ] Báo cáo bias trong verification.md
- **Trạng thái:** Todo

## T-R05-11 — BAP (tự nhiên, nhận ra người) + hiệu chỉnh trần level
- **Refs:** REQ-R05-24, spec §6.1, Q2, Q11
- **Depends:** T-R05-08, T-R05-09
- **Files:** `docs/08-qa/reports/bap-r05.md` (báo cáo), `crates/literaw-retouch/src/liquify/caps.rs` (chỉ `LEVEL_CAPS`)
- **Mô tả:** BAP §4.3 với biến thể mặc định ngữ cảnh / ×1,5 / tham chiếu; câu "nhận ra người"; đề xuất `LEVEL_CAPS`, ngưỡng id_drift level; không đổi trần tuyệt đối (CHG nếu cần).
- **Routing:** model=human · effort=high · agent=Trend Curator + UX + QA
- **Test trước:** TC-E2E-LIQ-005 (panel ≥ 30 người, tiêu chí Concept §4.3, theo nhóm Monk)
- **DoD:**
  - [ ] Báo cáo BAP
  - [ ] PR hằng số có golden mới được duyệt
- **Trạng thái:** Todo
