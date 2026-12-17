---
id: TASKS-R07
spec: SPEC-R07
status: Draft
---
# Tasks — SPEC-R07 (Chỉnh dáng thân)

Routing SDD §7.2: toán warp/mô hình = Sonnet high (Opus nếu fail 2 lần); spike = Opus high; IPC/sidecar/UI = Sonnet medium; fixture tổng hợp, i18n = Haiku; BAP, duyệt golden, trần, license = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f64 là tham chiếu (Constitution 4.2); không log toạ độ/đường dẫn; không ảnh người chưa release; không model ngoài `models.lock.json`; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** spec Approved (Constitution 13.1), R05 (lõi MLS/warp), M05 (`person`), CHG P13 + CHG thứ tự N15 (đề xuất), PO chốt Q-16 (đề xuất).

```mermaid
flowchart LR
  01-->03
  02-->03
  03-->04
  03-->05
  04-->06
  05-->06
  06-->07
  06-->08
  07-->09
  08-->09
```

## T-R07-01 — Kiểu tham số, guides, schema, trần (contracts → code)
- **Refs:** REQ-R07-01, REQ-R07-07, contracts/body_types.rs, contracts/body.schema.json
- **Depends:** —
- **Files:** `crates/literaw-retouch/src/body/{params,caps}.rs`, `crates/literaw-retouch/tests/body_params.rs`, `tools/gen-contracts/`
- **Mô tả:** `LiquifyBodyParams`, `BodyGuides`, `BodyMetrics`, `body_caps`; serde + schemars; validate khoảng, ≤ 8 lớp, guides trong [0, 1]; schema + TS sinh.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-BODY-001 (round-trip; schema sinh = contract; ngoài khoảng/lớp thứ 9 bị từ chối; không trường keypoint/mask)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-02 — Spike: dải Gauss, mật độ lưới, neo bàn chân/mép khung
- **Refs:** REQ-R07-06, REQ-R07-08, REQ-R07-10, plan §6, Q7
- **Depends:** —
- **Files:** `spikes/r07-body/` (nhánh `spike/r07-body`, không merge), `specs/features/SPEC-R07-body-reshape/verification.md` (chỉ mục báo cáo spike)
- **Mô tả:** So sánh σ ∈ {0,15; 0,25; 0,35}·|y_hip − y_waist|, lưới 33×65/65×129, chiến lược neo mép dưới trên SYN-BODY + 10 ảnh release; đo gợn, gập, oob, thời gian. Time-box 2 ngày.
- **Routing:** model=opus · effort=high · agent=spec-writer (Sonnet hiện thực mã spike)
- **Test trước:** — (spike; đầu ra là báo cáo + đề xuất hằng số)
- **DoD:**
  - [ ] Báo cáo trong verification.md §3
  - [ ] Hằng số được Imaging Lead duyệt
- **Trạng thái:** Todo

## T-R07-03 — Hệ thân, lấy biên từ mask, mô hình 3 slider, neo (CPU)
- **Refs:** REQ-R07-02, REQ-R07-03, REQ-R07-06, REQ-R07-07, REQ-R07-12, REQ-R07-18, body-models.md §1–3
- **Depends:** T-R07-01, T-R07-02
- **Files:** `crates/literaw-retouch/src/body/{guides,frame,contour,models}.rs`, `crates/literaw-retouch/tests/body_models.rs`, `crates/literaw-golden/fixtures/syn_body/`
- **Mô tả:** Hệ thân từ guides + GeomMap; biên từ mask α = 0,5; điểm điều khiển eo/hông/chân; neo đầu/mặt, bàn chân, trục, khung; kiểm hợp lệ guides (nghiêng > 35°, quá nhỏ, sai thứ tự).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BODY-002 (biên, số đo), TC-UNIT-BODY-003 (tuyến tính, trần ± 5 %), TC-INT-BODY-005 (guides không hợp lệ)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-04 — Trường thân: MLS lưới, falloff, Jacobian, λ_oob, đường thẳng nền
- **Refs:** REQ-R07-08, REQ-R07-09, REQ-R07-10, REQ-R07-13, REQ-R07-14, body-warp.md §2–5
- **Depends:** T-R07-03
- **Files:** `crates/literaw-retouch/src/body/field.rs`, `crates/literaw-retouch/tests/body_field.rs`
- **Mô tả:** Dùng `liquify::{mls, fold, lines}` (R05); hộp ảnh hưởng + falloff; λ_fold trên trường tổng; λ_oob; `protect_lines` bán kính 0,04·B; số đo đường cong.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BODY-004 (u ≡ 0, neo mặt), TC-UNIT-BODY-005 (Jacobian), TC-UNIT-BODY-006 (oob = 0, không inpainting), TC-UNIT-BODY-008 (đường nền)
- **DoD:**
  - [ ] Code + test xanh; bench giải lưới ≤ 4 ms CPU Tier B
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-05 — Số đo, `scale_to_caps`, IPC metrics
- **Refs:** REQ-R07-15, REQ-R07-16, body-models.md §4
- **Depends:** T-R07-03
- **Files:** `crates/literaw-retouch/src/body/{metrics,caps}.rs`, `src-tauri/src/commands/retouch.rs`, `crates/literaw-retouch/tests/body_caps.rs`
- **Mô tả:** `BodyMetrics`; λ dạng đóng; `ret_get_metrics.bodies[]`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-BODY-009 (λ tối đại, làm tròn về 0), TC-INT-BODY-003 (R06 mock)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-06 — Ghép trường vào N15 + GPU warp chung (1 pass), tile
- **Refs:** REQ-R07-11, REQ-R07-19, REQ-R07-20, REQ-R07-21, body-warp.md §3, §6
- **Depends:** T-R07-04, T-R07-05
- **Files:** `crates/literaw-core/src/nodes/retouch.rs`, `crates/literaw-gpu/src/kernels/warp/`, `crates/literaw-golden/tests/body.rs`, `benches/body.rs`
- **Mô tả:** Thứ tự `liquify_face → liquify_body → liquify_manual`; mở rộng `WarpUniforms`; parity CPU/GPU; halo tile theo trường tổng.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BODY-007 (bit-identical khi tham số 0), TC-GOLD-BODY-002, TC-INT-BODY-006, TC-GOLD-BODY-004, TC-PERF-BODY-001
- **DoD:**
  - [ ] Code + test xanh; golden được Imaging Lead duyệt
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-07 — Gợi ý guide từ pose model (sau LicenseGate, tùy chọn)
- **Refs:** REQ-R07-04, REQ-R07-05, REQ-R07-24, body-models.md §1.4
- **Depends:** T-R07-06
- **Files:** `crates/literaw-ai/src/tasks/pose.rs`, `src-tauri/src/commands/retouch.rs`, `crates/literaw-ai/tests/pose_gate.rs`
- **Mô tả:** Chỉ chạy khi model có trong `models.lock.json` và qua gate; keypoint → guides đề xuất; chưa xác nhận không ghi. Khi không có model: lệnh trả `E_MODEL_UNAVAILABLE`, UI ẩn nút. **Không** thêm model vào lock trong task này (cần Legal, Q8).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BODY-002 (không model → ẩn; mock qua gate → đề xuất, Hủy không ghi), TC-INT-BODY-001 (không keypoint trong sidecar/log)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-08 — UI panel Dáng thân, guide trên viewer, xác nhận preset/sync, i18n
- **Refs:** REQ-R07-17, REQ-R07-23, spec §6
- **Depends:** T-R07-06
- **Files:** `ui/src/lib/panels/retouch/BodyPanel.svelte`, `ui/src/lib/viewer/overlays/BodyGuides.svelte`, `locales/vi.json`, `locales/en.json`, `ui/e2e/body.spec.ts`
- **Mô tả:** Đặt/kéo guide (chuột + bàn phím), 3 slider với vạch trần ngữ cảnh, trạng thái giới hạn, hộp xác nhận khi preset/sync; key `retouch.body.*` 4 trường.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-BODY-001, TC-E2E-BODY-002, TC-E2E-BODY-003, TC-E2E-BODY-004, TC-E2E-BODY-006, TC-INT-BODY-004
- **DoD:**
  - [ ] Code + test xanh (`pnpm test`, `pnpm e2e`)
  - [ ] i18n vi+en, tooltip key, `pnpm i18n:check`
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R07-09 — Golden đường nền + bias vóc dáng/Monk + BAP
- **Refs:** REQ-R07-14, REQ-R07-22, AC-R07-08, AC-R07-14
- **Depends:** T-R07-07, T-R07-08
- **Files:** `crates/literaw-golden/tests/body_bias.rs`, `golden/body/`, `specs/features/SPEC-R07-body-reshape/verification.md`
- **Mô tả:** G-BODY (release, đa vóc dáng/giới/trang phục/Monk), CI95 bootstrap; BAP trục "tự nhiên". Thiếu dữ liệu → "không đủ dữ liệu", không tính đạt.
- **Routing:** model=human · effort=high · agent=test-writer (QA + Trend Curator duyệt)
- **Test trước:** TC-GOLD-BODY-001, TC-GOLD-BODY-003, TC-GOLD-BODY-005, TC-E2E-BODY-005
- **DoD:**
  - [ ] Báo cáo bias + BAP trong verification.md
  - [ ] Golden được duyệt (Constitution 4.4)
- **Trạng thái:** Todo
