---
id: TASKS-R06
spec: SPEC-R06
status: Active
---
# Tasks — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

Routing SDD §7.2: logic luật/limit/phân giải = Sonnet medium–high; IPC/UI = Sonnet medium; test bảng biên, i18n = Haiku; hiệu chỉnh ngưỡng, BAP, văn bản cảnh báo = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; không log số đo màu/toạ độ/đường dẫn; không hardcode chuỗi UI; cập nhật tasks/RTM/verification; không sửa spec Approved.

Đồ thị nội bộ: `01 → {02,03,09}; {02,03} → 04 → 05 → 06 → 07; {07,09} → 08 → 10`. Dùng fixture số đo của R01–R05 cho logic thuần; nối nguồn số đo thật ở T-R06-07.

## T-R06-01 — Kiểu hợp đồng + phân giải Context Profile
- **Refs:** REQ-R06-21, REQ-R06-22, contracts/guardrail_types.rs, contracts/context-defaults.md
- **Depends:** T-L04-01, T-P02-02
- **Files:** `crates/literaw-retouch/src/guard/{types,context}.rs`, `crates/literaw-retouch/tests/guard_context.rs`
- **Mô tả:** kiểu `Rule`, `Severity`, `Warning`, `ResolvedContext`, `LimitReport`…; phân giải bản ghi đã chuẩn hóa từ L04, hợp nhất ghi đè hệ thống, kẹp, dự phòng `none`, `defaults_for(ctx)`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-008 (snapshot 16 dòng §2), TC-UNIT-GRD-009 (profile hỏng → kẹp/`none`, log warn, không panic)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #709)

## T-R06-02 — Luật G-01..G-06 theo mặt + vectorscope
- **Refs:** REQ-R06-02, REQ-R06-03, REQ-R06-04, REQ-R06-05, REQ-R06-06, REQ-R06-07, REQ-R06-08, contracts/guardrail-rules.md
- **Depends:** T-R06-01
- **Files:** `crates/literaw-retouch/src/guard/{rules_face,vectorscope}.rs`, `crates/literaw-retouch/tests/guard_rules_face.rs`
- **Mô tả:** hàm điều kiện thuần cho G-01..G-06 (ngưỡng ⚙ từ ngữ cảnh, tham số ICU `{x}`, `{part}`), G-02 thay G-01; `skin_line_dev_deg` theo §5.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-002, TC-UNIT-GRD-003, TC-UNIT-GRD-004 (bảng biên ở AC-R06-02..04; màu tổng hợp góc biết trước)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #720)

## T-R06-03 — Luật G-07..G-13
- **Refs:** REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-12, REQ-R06-13, REQ-R06-14
- **Depends:** T-R06-01
- **Files:** `crates/literaw-retouch/src/guard/rules_image.rs`, `crates/literaw-retouch/tests/guard_rules_image.rs`
- **Mô tả:** G-07, G-08, G-09 (1 lần/ảnh), G-10 theo kết quả sync U08, G-11; G-12/G-13 mức vàng, dùng tên trường R04/R05, chỉ hình học cho G-13.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-005, TC-UNIT-GRD-006 (ngưỡng vàng, metric thiếu và `Limited::Identity`)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #722)

## T-R06-04 — Engine: evaluate, sắp xếp, trễ, dismiss, số đo panel
- **Refs:** REQ-R06-01, REQ-R06-15, REQ-R06-18, REQ-R06-19, REQ-R06-23, REQ-R06-24
- **Depends:** T-R06-02, T-R06-03
- **Files:** `crates/literaw-retouch/src/guard/{engine,hysteresis,meter}.rs`, `crates/literaw-retouch/tests/guard_engine.rs`, `crates/literaw-retouch/benches/guard.rs`
- **Mô tả:** `evaluate` thuần, thứ tự ổn định, trễ theo bảng luật, lọc dismiss trong trạng thái phiên, `plastic` + bốn thanh. UI giữ tập cảnh báo hiển thị khi kéo.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-GRD-001 (xác định, proptest hoán vị), TC-UNIT-GRD-010 (`plastic`), TC-PERF-GRD-001 (≤ 1 ms 16 mặt)
- **DoD:**
  - [x] Code + test + bench xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #726)

## T-R06-05 — `limit()` cho nguồn tự động + LimitReport
- **Refs:** REQ-R06-20, REQ-R06-28, contracts/guardrail-rules.md
- **Depends:** T-R06-04, T-R01-01, T-R02-01, T-R03-01, T-R04-01, T-R05-04
- **Files:** `crates/literaw-retouch/src/guard/limit.rs`, `crates/literaw-core/src/lib.rs`, `crates/literaw-retouch/tests/guard_limit.rs`
- **Mô tả:** `limit(source)` gọi `level_defaults`/`AUTO_CAP` (R01–R04), `scale_to_caps` (R05); `manual` = đồng nhất; báo cáo từng tham số với `reason_key`; cung cấp qua lõi cho T-U08-08 và T-R06-07.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-GRD-004 (retouch_recipe của L01, sync đã xác nhận, trần level 1 ở graduation, manual không đổi)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #730)

## T-R06-06 — Hành động có xem trước và một bước History
- **Refs:** REQ-R06-17, REQ-R06-19, contracts/ipc-guardrails.md
- **Depends:** T-R06-05, T-P13-10
- **Files:** `crates/literaw-retouch/src/guard/actions.rs`, `crates/literaw-retouch/tests/guard_actions.rs`, `crates/literaw-app/src/session/edit_session.rs`, `crates/literaw-app/tests/guard_history.rs`
- **Mô tả:** `natural`, `restore_texture`, `reduce_to_limit` (tìm nhị phân ≤ 8 vòng cho G-05/G-12), `protect_lines`; diff xem trước, so version, một bước History cho diff thực; dismiss trong EditSession.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-GRD-002 (lưu/export vẫn chạy, diff cũ bị từ chối, undo một bước), TC-INT-GRD-003 (ẩn trong phiên, mức tăng tái hiện, đóng/mở tính lại, sidecar không đổi)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #752)

## T-R06-07 — IPC + sự kiện
- **Refs:** REQ-R06-12, REQ-R06-16, REQ-R06-20, REQ-R06-23, REQ-R06-27, contracts/ipc-guardrails.md
- **Depends:** T-R06-06, T-R01-10, T-R02-07, T-R03-09, T-R04-07, T-R05-08, T-M04-09, T-P11-15, T-L01-05, T-U08-08, T-U08-18
- **Files:** `crates/literaw-app/src/ipc/{retouch_guardrails,events,mod,version}.rs`, `crates/literaw-app/src/session/edit_session.rs`, `crates/literaw-app/src/batch/{retouch,apply}.rs`, `crates/literaw-app/src/preset/{commands,plan}.rs`, `crates/literaw-app/{build.rs,capabilities/main.json,tests/guard_ipc.rs}`, `tools/gen-contracts/`, `ui/src/lib/ipc/`
- **Mô tả:** `guard_list`, `guard_action`, `guard_dismiss`, `guard_apply_full`, mở rộng `ret_get_metrics`; nối ret_apply_auto/preset/sync và sự kiện `dev://guard-*` (kể cả kết quả G-10 sau lô sync); đăng ký quyền và sinh lại bindings theo F04. Dùng lại mã lỗi. Log chỉ mã luật/mức/số lượng hoặc mã lỗi dữ liệu tĩnh.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-GRD-001 (đếm ảnh đủ điều kiện thực sự áp, báo G-10 một lần/lô), TC-INT-GRD-005 (0 byte mạng, log sạch; thiếu phiên, báo cáo hết hiệu lực)
- **DoD:**
  - [x] Code + test xanh; kiểu TS sinh bởi tauri-specta
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #TBD)

## T-R06-08 — UI: panel, toast, LimitNotice, a11y
- **Refs:** REQ-R06-16, REQ-R06-17, REQ-R06-18, REQ-R06-20, REQ-R06-26
- **Depends:** T-R06-07, T-R06-09
- **Files:** `ui/src/lib/panels/retouch/guard/{GuardPanel,GuardToast,MeterBars,LimitNotice}.svelte`, `ui/src/lib/panels/retouch/`, `ui/e2e/guard.spec.ts`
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
- **Depends:** T-R06-01, T-F05-12
- **Files:** `locales/{vi,en}.json`, `docs/05-ux/06_USER_GUIDE_STRUCTURE.md`, `docs/05-ux/user-guide/{vi,en}/09-preset-va-ngu-canh.md` và artefact i18n/guide sinh lại theo F05/U06
- **Mô tả:** tool-leaf `retouch.guard.*`, chuỗi `common.warning.guard_*`, `common.guard.*`, `common.history.guard_*` theo spec §6.2; thêm heading `{#canh-bao-lam-dep}` ở cả hai chương guide; thông điệp từ 09_BEAUTY §8 chuyển ICU; tooltip ngắn ≤ 80 ký tự; văn bản trung tính.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-GRD-007 (`pnpm i18n:check`: 4 trường tooltip và message riêng cho mỗi luật, placeholder khớp, độ dài)
- **DoD:**
  - [x] i18n:check xanh
  - [x] Content vi/en đã rà soát
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #742)

## T-R06-10 — Hiệu chỉnh: bias Monk + BAP mặc định ngữ cảnh
- **Refs:** REQ-R06-25, REQ-R06-28
- **Depends:** T-R06-08, T-M04-14, T-R01-13, T-R04-10, T-R05-11
- **Files:** `crates/literaw-testkit/tests/guard_bias.rs`, `crates/literaw-retouch/benches/guard.rs`, `specs/features/SPEC-R06-beauty-guardrails/verification.md`
- **Mô tả:** chạy tỉ lệ cảnh báo theo nhóm Monk (CI95 bootstrap), tỉ lệ G-06 trên ảnh gốc, BAP 6 ngữ cảnh ≥ 95 % không vàng/đỏ; đo p95 trên Tier B và lưu kết quả; nếu cần đổi ngưỡng đã khóa thì đề xuất CHG.
- **Routing:** model=human · effort=high · agent=—
- **Test trước:** TC-GOLD-GRD-001, TC-GOLD-GRD-002 (fixture có release, thiếu mẫu không tính đạt), TC-PERF-GRD-001
- **DoD:**
  - [ ] Báo cáo bias + BAP đính kèm verification
  - [ ] Trend Curator + QA ký
- **Trạng thái:** Todo
