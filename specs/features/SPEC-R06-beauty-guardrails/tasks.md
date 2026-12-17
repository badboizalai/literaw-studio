---
id: TASKS-R06
spec: SPEC-R06
status: Draft
---
# Tasks — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

Routing SDD §7.2: logic luật/limit/phân giải = Sonnet medium–high; IPC/UI = Sonnet medium; test bảng biên, i18n = Haiku; hiệu chỉnh ngưỡng, BAP, văn bản cảnh báo = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; không log số đo màu/toạ độ/đường dẫn; không hardcode chuỗi UI; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** R01 (`SkinMetrics`, `level_defaults`), R04 (`FeatureMetrics`, `AUTO_CAP`), R05 (`LiquifyMetrics`, `scale_to_caps`), L04 (dữ liệu ngữ cảnh) — làm trước với số đo giả theo hợp đồng.

```mermaid
flowchart LR
  01-->02
  01-->03
  02-->04
  03-->04
  04-->05
  04-->06
  05-->07
  06-->07
  07-->08
  07-->09
  08-->10
```

## T-R06-01 — Kiểu hợp đồng + phân giải Context Profile
- **Refs:** REQ-R06-21, REQ-R06-22, contracts/guardrail_types.rs, contracts/context-defaults.md
- **Depends:** —
- **Files:** `crates/literaw-retouch/src/guard/{types,context}.rs`, `crates/literaw-retouch/tests/guard_context.rs`, `tools/gen-contracts/`
- **Mô tả:** kiểu `Rule`, `Severity`, `Warning`, `ResolvedContext`, `LimitReport`…; `ContextResolver` đọc phần retouch/guardrail của profile, hợp nhất ghi đè, kẹp, dự phòng `none`, `defaults_for(ctx)`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-008 (snapshot 16 dòng §2), TC-UNIT-GRD-009 (profile hỏng → kẹp/`none`, log warn, không panic)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] gen-contracts sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-02 — Luật G-01..G-06 theo mặt + vectorscope
- **Refs:** REQ-R06-02, REQ-R06-03, REQ-R06-04, REQ-R06-05, REQ-R06-06, REQ-R06-07, REQ-R06-08, contracts/guardrail-rules.md
- **Depends:** T-R06-01
- **Files:** `crates/literaw-retouch/src/guard/{rules_face,vectorscope}.rs`, `crates/literaw-retouch/tests/guard_rules_face.rs`
- **Mô tả:** hàm điều kiện thuần cho G-01..G-06 (ngưỡng ⚙ từ ngữ cảnh, tham số ICU `{x}`, `{part}`), G-02 thay G-01; `skin_line_dev_deg` theo §5.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-002, TC-UNIT-GRD-003, TC-UNIT-GRD-004 (bảng biên ở AC-R06-02..04; màu tổng hợp góc biết trước)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-03 — Luật ảnh/ngữ cảnh G-07..G-11 + G-12/G-13 sau cờ
- **Refs:** REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-12, REQ-R06-13, REQ-R06-14
- **Depends:** T-R06-01
- **Files:** `crates/literaw-retouch/src/guard/rules_image.rs`, `crates/literaw-retouch/tests/guard_rules_image.rs`
- **Mô tả:** G-07, G-08, G-09 (1 lần/ảnh), G-10 theo sự kiện batch, G-11; G-12/G-13 sau `guard_g12`/`guard_g13`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-005, TC-UNIT-GRD-006, TC-INT-GRD-001
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-04 — Engine: evaluate, sắp xếp, trễ, dismiss, panel
- **Refs:** REQ-R06-01, REQ-R06-15, REQ-R06-18, REQ-R06-19, REQ-R06-23, REQ-R06-24
- **Depends:** T-R06-02, T-R06-03
- **Files:** `crates/literaw-retouch/src/guard/{engine,hysteresis,meter}.rs`, `crates/literaw-retouch/tests/guard_engine.rs`, `crates/literaw-retouch/benches/guard.rs`
- **Mô tả:** `evaluate` thuần, thứ tự ổn định, trễ theo §2, đóng băng khi kéo, lọc dismiss (hiện lại khi tăng mức), `plastic` + bốn thanh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-001 (xác định, proptest hoán vị), TC-UNIT-GRD-010 (`plastic`), TC-PERF-GRD-001 (≤ 1 ms 16 mặt)
- **DoD:**
  - [ ] Code + test + bench xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-05 — `limit()` cho nguồn tự động + LimitReport
- **Refs:** REQ-R06-20, REQ-R06-28, contracts/guardrail-rules.md
- **Depends:** T-R06-04
- **Files:** `crates/literaw-retouch/src/guard/limit.rs`, `crates/literaw-retouch/tests/guard_limit.rs`
- **Mô tả:** `limit(source)` gọi `level_defaults`/`AUTO_CAP` (R01–R04), `scale_to_caps` (R05); `manual` = đồng nhất; báo cáo từng tham số với `reason_key`; nối vào `ret_apply_auto`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-GRD-004 (preset vượt trần ngữ cảnh → giữ lại + báo cáo; manual không đổi)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-06 — Hành động một bước + sidecar dismiss
- **Refs:** REQ-R06-17, REQ-R06-19, contracts/ipc-guardrails.md
- **Depends:** T-R06-04
- **Files:** `crates/literaw-retouch/src/guard/actions.rs`, `crates/literaw-retouch/tests/guard_actions.rs`, `crates/literaw-io/src/sidecar/guard.rs`
- **Mô tả:** `natural`, `restore_texture`, `reduce_to_limit` (tìm nhị phân ≤ 8 vòng cho G-05/G-12), `protect_lines`, `disable_for_context`; diff xem trước; một bước lịch sử; `guard.dismissed` trong sidecar (sau CHG P13, lùi: chỉ trong phiên).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-GRD-002, TC-INT-GRD-003
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-07 — IPC + sự kiện
- **Refs:** REQ-R06-16, REQ-R06-27, contracts/ipc-guardrails.md
- **Depends:** T-R06-05, T-R06-06
- **Files:** `src-tauri/src/commands/guard.rs`, `src-tauri/tests/guard_ipc.rs`
- **Mô tả:** `guard_list`, `guard_action`, `guard_dismiss`, `guard_apply_full`, `ctx_resolve`, mở rộng `ret_get_metrics`; sự kiện `dev://guard-*`; log chỉ mã luật/mức.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-GRD-005 (0 byte mạng, log sạch)
- **DoD:**
  - [ ] Code + test xanh; kiểu TS sinh bởi tauri-specta
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-08 — UI: panel, toast, LimitNotice, a11y
- **Refs:** REQ-R06-16, REQ-R06-17, REQ-R06-18, REQ-R06-20, REQ-R06-26
- **Depends:** T-R06-07
- **Files:** `ui/src/lib/retouch/guard/{GuardPanel,GuardToast,MeterBars,LimitNotice}.svelte`, `ui/e2e/guard.spec.ts`
- **Mô tả:** danh sách cảnh báo theo mặt, toast sau khi thả (gộp), xem trước diff, "Áp đủ mức", aria-live (đỏ assertive), biểu tượng + chữ, bàn phím.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-GRD-001, TC-E2E-GRD-002, TC-E2E-GRD-003, TC-E2E-GRD-004
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm e2e` xanh
  - [ ] Không chuỗi hardcode
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-09 — i18n vi/en + tooltip + guide anchor
- **Refs:** REQ-R06-16, REQ-R06-26
- **Depends:** T-R06-07
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/06_USER_GUIDE_STRUCTURE.md` (anchor, qua Content)
- **Mô tả:** key `retouch.guard.*`, `history.guard.*` theo spec §6.2; thông điệp từ 09_BEAUTY §8 chuyển ICU; tooltip ngắn ≤ 80 ký tự; văn bản trung tính.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-GRD-007 (`pnpm i18n:check`: đủ 5 trường mỗi luật, placeholder khớp, độ dài)
- **DoD:**
  - [ ] i18n:check xanh
  - [ ] Content duyệt văn bản vi/en
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R06-10 — Hiệu chỉnh: bias Monk + BAP mặc định ngữ cảnh
- **Refs:** REQ-R06-25, REQ-R06-28
- **Depends:** T-R06-05, T-R06-08
- **Files:** `crates/literaw-golden/tests/guard_bias.rs`, `specs/features/SPEC-R06-beauty-guardrails/verification.md`
- **Mô tả:** chạy tỉ lệ cảnh báo theo nhóm Monk (CI95 bootstrap), tỉ lệ G-06 trên ảnh gốc, BAP 6 ngữ cảnh ≥ 95 % không vàng/đỏ; đề xuất chỉnh ngưỡng `[ƯỚC LƯỢNG]` qua dữ liệu ngữ cảnh.
- **Routing:** model=human · effort=high · agent=—
- **Test trước:** TC-GOLD-GRD-001, TC-GOLD-GRD-002
- **DoD:**
  - [ ] Báo cáo bias + BAP đính kèm verification
  - [ ] Trend Curator + QA ký
- **Trạng thái:** Todo
