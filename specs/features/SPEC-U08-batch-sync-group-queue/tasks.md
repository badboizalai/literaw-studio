---
id: TASKS-U08
spec: SPEC-U08
status: Draft
---
# Tasks — SPEC-U08

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest`, `pnpm test`); `cargo fmt`, `clippy -D warnings`, ESLint, `svelte-check` sạch; key i18n vi + en cùng PR; mọi control có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; log không đường dẫn/tên nhóm người.

Đồ thị: `01 → 02 → {03, 04}`; `03 → 05 → 06`; `{03, 04} → 07`; `{06, 07} → 08 → 13`; `03 → 16 → 17`; `09 → 10 → 11`; `{06, 11} → 12`; `{06, 12, 13, 17} → 14 → 15`.

## T-U08-01 — Kiểu hợp đồng + phân nhóm path (`CopyGroup`, bảng nhóm sinh từ L01 + crop/masks/liquify)
- **Refs:** REQ-U08-01, REQ-U08-02, AC-U08-01, `contracts/copy-groups.md`, `contracts/batch_types.rs`
- **Depends:** T-L01-01
- **Files:** `crates/literaw-pipeline/src/batch/{mod.rs,groups.rs}`, `crates/literaw-pipeline/tests/batch_groups.rs`
- **Mô tả:** Test fail nếu lá `DevelopParams` không thuộc đúng 1 nhóm; `heal` và lá `never` khác bị loại; mặc định theo DEC-105.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-001
- **DoD:**
  - [ ] DoD chung; `cargo run -p gen-contracts` diff sạch
- **Trạng thái:** Todo

## T-U08-02 — `SettingsClipboard` + `plan_sync` thuần (bit-identical ngoài nhóm, mask chuẩn hóa, liquify cần xác nhận)
- **Refs:** REQ-U08-01, REQ-U08-02, REQ-U08-08, AC-U08-01, AC-U08-06
- **Depends:** T-U08-01, T-P13-09
- **Files:** `crates/literaw-pipeline/src/batch/{clipboard.rs,sync.rs}`, `crates/literaw-pipeline/tests/batch_plan.rs`
- **Mô tả:** Proptest: mọi path ngoài nhóm bằng nhau theo canonical bytes; ghép `faceId` cho liquify qua API M03 (mock trong test).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-001, TC-INT-BAT-005 (phần plan)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-03 — Áp sync hàng loạt qua `SidecarWriter` + History ngoài session + `SyncReport` + guardrail
- **Refs:** REQ-U08-03, REQ-U08-04, REQ-U08-05, REQ-U08-07, AC-U08-02, AC-U08-03, AC-U08-05
- **Depends:** T-U08-02, T-P13-06, T-R06-05
- **Files:** `crates/literaw-pipeline/src/batch/apply.rs`, `crates/literaw-pipeline/tests/batch_apply.rs`, `crates/literaw-pipeline/benches/batch_sync.rs`
- **Mô tả:** Lỗi từng ảnh không dừng lô; ảnh đang mở đi qua ParamStore; bench 200 sidecar.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-BAT-002, TC-INT-BAT-004, TC-PERF-BAT-001
- **DoD:**
  - [ ] DoD chung; số đo bench vào verification
- **Trạng thái:** Todo

## T-U08-04 — `BatchUndo` theo `batchId` (bỏ qua ảnh đã chỉnh tiếp)
- **Refs:** REQ-U08-06, AC-U08-04
- **Depends:** T-U08-02
- **Files:** `crates/literaw-pipeline/src/batch/undo.rs`, `crates/literaw-pipeline/tests/batch_undo.rs`
- **Mô tả:** Lưu inverse ops + `paramsVersionAfter`; chờ Q-U08-02 cho `meta.last_batch_id` (trước đó chỉ trong bộ nhớ phiên).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BAT-003
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-05 — IPC `batch_copy/paste/sync/undo` + event + mã lỗi
- **Refs:** REQ-U08-01, REQ-U08-03, REQ-U08-04, REQ-U08-06, REQ-U08-27, `contracts/ipc-batch.md`, AC-U08-20
- **Depends:** T-U08-03, T-F04-06
- **Files:** `crates/literaw-app/src/commands/batch.rs`, `crates/literaw-app/tests/batch_ipc.rs`
- **Mô tả:** Job `batch.sync` qua JobRegistry; log chỉ số lượng/jobId (kiểm grep trong test).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BAT-013
- **DoD:**
  - [ ] DoD chung; `gen-contracts` diff sạch
- **Trạng thái:** Todo

## T-U08-06 — UI: `CopyGroupsDialog`, Dán, Đồng bộ, ảnh chủ, toast báo cáo + hoàn tác lô, phím tắt
- **Refs:** REQ-U08-01, REQ-U08-02, REQ-U08-04, REQ-U08-06, REQ-U08-08, REQ-U08-11, REQ-U08-26, AC-U08-01, AC-U08-06, AC-U08-08, AC-U08-19
- **Depends:** T-U08-05, T-U01-04, T-U01-08, T-U02-12
- **Files:** `ui/src/lib/batch/{CopyGroupsDialog.svelte,SyncReportToast.svelte,PrimaryBadge.svelte,store.svelte.ts}`, `ui/tests/batch/*.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Đăng ký `batch.copy|paste|sync` vào ShortcutRegistry; hộp xác nhận liquify; ICU plural.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-BAT-006, TC-E2E-BAT-001, TC-E2E-BAT-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-07 — Tự đồng bộ: actor debounce 300 ms + công tắc + chỉ báo
- **Refs:** REQ-U08-09, REQ-U08-10, AC-U08-07
- **Depends:** T-U08-04, T-U08-03
- **Files:** `crates/literaw-pipeline/src/batch/autosync.rs`, `crates/literaw-pipeline/tests/autosync.rs`, `ui/src/lib/batch/AutoSyncToggle.svelte`, `tools/bench/batch/autosync.*`
- **Mô tả:** Không lan undo/crop/mask/liquify/heal; tự tắt khi chọn ≤ 1 hoặc đổi thư mục; đo p95 ảnh chủ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-BAT-006, TC-PERF-BAT-002
- **DoD:**
  - [ ] DoD chung; chênh p95 ≤ 2 ms (ghi verification)
- **Trạng thái:** Todo

## T-U08-08 — Retouch theo nhóm (hệ số Amount từng nhóm, nhóm chọn tay hoặc nhóm người)
- **Refs:** REQ-U08-18, AC-U08-14
- **Depends:** T-U08-06, T-U08-07
- **Files:** `crates/literaw-pipeline/src/batch/group_apply.rs`, `crates/literaw-pipeline/tests/group_apply.rs`, `ui/src/lib/batch/faces/GroupApplyDialog.svelte`
- **Mô tả:** Recipe × hệ số → `limit()`; một job `batch.sync` cho mọi nhóm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BAT-010
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-09 — `FaceStore` (SQLite + DPAPI), đồng ý theo thư mục, xóa theo thư mục/toàn bộ
- **Refs:** REQ-U08-13, REQ-U08-14, REQ-U08-15, AC-U08-10, AC-U08-11, `contracts/face-grouping.md`
- **Depends:** T-U02-02
- **Files:** `crates/literaw-ai/src/faces/store.rs`, `crates/literaw-ai/tests/face_store.rs`
- **Mô tả:** Chạy được trước khi có model (dữ liệu giả); kiểm vector không đọc được khi mở DB thô; xóa khi U02 gỡ thư mục.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-BAT-007, TC-INT-BAT-008
- **DoD:**
  - [ ] DoD chung; Legal review mô tả lưu trữ
- **Trạng thái:** Todo

## T-U08-10 — `FaceEmbedder` + căn chỉnh 5 điểm + entry lock `face_embed` (sau license gate)
- **Refs:** REQ-U08-12, REQ-U08-16, AC-U08-09, AC-U08-12
- **Depends:** T-U08-09, T-M03-07, T-M02-09
- **Files:** `crates/literaw-ai/src/faces/embed.rs`, `crates/literaw-ai/tests/face_embed.rs`, `models/models.lock.json`
- **Mô tả:** Chặn tới khi Q-U08-04 đóng: trước đó trait + backend giả; entry lock chỉ thêm khi 3 license xanh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-003
- **DoD:**
  - [ ] DoD chung; `speclint` model gate xanh
- **Trạng thái:** Todo

## T-U08-11 — Gom cụm tất định + mặt chính + ràng buộc sửa tay + IPC `face_*`
- **Refs:** REQ-U08-16, REQ-U08-17, AC-U08-12, AC-U08-13, `contracts/ipc-batch.md`
- **Depends:** T-U08-10
- **Files:** `crates/literaw-ai/src/faces/cluster.rs`, `crates/literaw-ai/tests/face_cluster.rs`, `crates/literaw-app/src/commands/faces.rs`
- **Mô tả:** Agglomerative average-linkage cosine; thứ tự ổn định; must-link/cannot-link.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-004, TC-INT-BAT-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-12 — UI "Người": panel nhóm, hộp đồng ý, đổi tên/gộp/tách/ẩn, xóa dữ liệu
- **Refs:** REQ-U08-12, REQ-U08-13, REQ-U08-15, REQ-U08-17, REQ-U08-26, AC-U08-09, AC-U08-10, AC-U08-13
- **Depends:** T-U08-11, T-U08-06
- **Files:** `ui/src/lib/batch/faces/{PeoplePanel.svelte,ConsentDialog.svelte}`, `ui/tests/batch/faces.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Ẩn hoàn toàn khi cờ tắt/model không ready; listbox bàn phím; tên mặc định "Người n".
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-BAT-003, TC-E2E-BAT-003, TC-E2E-BAT-004
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-13 — `JobQueue` bền: ưu tiên, 1 export active, pause/resume/cancel, `queue.json`, khôi phục sau crash
- **Refs:** REQ-U08-19, REQ-U08-20, REQ-U08-21, REQ-U08-22, REQ-U08-23, REQ-U08-24, AC-U08-15, AC-U08-16, AC-U08-17, AC-U08-18, `contracts/queue.schema.json`
- **Depends:** T-U08-08, T-P12-11, T-P12-12, T-F04-06
- **Files:** `crates/literaw-app/src/queue/{job_queue.rs,persist.rs}`, `crates/literaw-app/tests/job_queue.rs`, `crates/literaw-app/src/commands/queue.rs`
- **Mô tả:** Chờ Q-U08-07 cho `exp_start{paramsSnapshot}`; fault injection kill giữa job.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-005, TC-INT-BAT-011, TC-INT-BAT-012
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-14 — UI hàng đợi SCR-07 + chỉ báo thanh trạng thái + hộp "Còn N tác vụ"
- **Refs:** REQ-U08-19, REQ-U08-23, REQ-U08-25, REQ-U08-26, AC-U08-15, AC-U08-17, AC-U08-19
- **Depends:** T-U08-13, T-U08-12, T-U08-06, T-U01-10
- **Files:** `ui/src/lib/batch/queue/{QueueView.svelte,QueueRow.svelte,ResumePrompt.svelte}`, `ui/tests/batch/queue.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Sắp xếp lại bằng kéo và `Alt+↑/↓`; `aria-live` tiến độ (≤ 1 thông báo/5 s).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-BAT-005, TC-E2E-BAT-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U08-15 — E2E 200 ảnh + bench + a11y + offline + verification + CHG đề xuất (API §10, P12 snapshot, P13 batch id)
- **Refs:** AC-U08-01…22, Q-U08-01…09
- **Depends:** T-U08-14, T-U08-17
- **Files:** `e2e/batch/*.spec.ts`, `tools/bench/batch/**`, `specs/features/SPEC-U08-batch-sync-group-queue/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Chạy TC-E2E-005 đầy đủ trên Windows Tier B; Opus review; đề xuất CHG cho hợp đồng ngoài spec.
- **Routing:** model=haiku · effort=medium · agent=test-writer + model=opus · effort=high · agent=reviewer
- **Test trước:** TC-E2E-005, TC-E2E-BAT-007, TC-PERF-BAT-003, TC-PERF-BAT-004, TC-PERF-BAT-005, TC-E2E-016, TC-E2E-018, TC-E2E-021
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng; số đo vào verification
- **Trạng thái:** Todo

## T-U08-16 — `match_plan` khớp phơi sáng/WB (proxy → L*/trung tính → ΔEV, temp, tint; skip/flag) + áp qua sync
- **Refs:** REQ-U08-28, REQ-U08-29, REQ-U08-30, REQ-U08-31, AC-U08-21, AC-U08-22
- **Depends:** T-U08-03, T-U08-04, T-P05-05, T-P05-06, T-P05-20
- **Files:** `crates/literaw-pipeline/src/batch/match_ref.rs`, `crates/literaw-pipeline/tests/batch_match.rs`, `crates/literaw-pipeline/benches/batch_match.rs`
- **Mô tả:** `match_plan` thuần (chia đôi 24 vòng, Newton ≤ 8 vòng); tạo `PatchOps` cho `exposure.ev`/`wb.*` rồi áp bằng `apply.rs` + `BatchUndo`; skip `clipped`/`extreme`/`no_neutral`; proptest tính đơn điệu + tất định (1/8 luồng); harness mean L\* ≤ 2 trên BATCH-MATCH-20; bench 200 ảnh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BAT-007, TC-INT-BAT-014, TC-INT-BAT-015, TC-PERF-BAT-006
- **DoD:**
  - [ ] DoD chung; `cargo run -p gen-contracts` diff sạch
- **Trạng thái:** Todo

## T-U08-17 — IPC `batch_match` + UI "Khớp phơi sáng/WB…" (chọn tham chiếu, 2 tích, báo cáo skip) + i18n/tooltip/guide
- **Refs:** REQ-U08-26, REQ-U08-27, REQ-U08-28, REQ-U08-30, AC-U08-19, AC-U08-20, AC-U08-22, `contracts/ipc-batch.md`
- **Depends:** T-U08-16, T-U08-06
- **Files:** `crates/literaw-app/src/commands/batch.rs`, `crates/literaw-app/tests/batch_match_ipc.rs`, `ui/src/lib/batch/MatchDialog.svelte`, `ui/tests/batch/match.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Job `batch.match` qua JobRegistry; hộp thoại dùng lại `PrimaryBadge`/`SyncReportToast` (thêm lý do `clipped/extreme/no_neutral`); tool-leaf `batch.match.button`, `batch.match.exposure`, `batch.match.wb`; log chỉ số lượng/jobId.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-BAT-008, TC-INT-BAT-013 (phần log)
- **DoD:**
  - [ ] DoD chung; `gen-contracts` diff sạch
- **Trạng thái:** Todo
