---
id: TASKS-P13
spec: SPEC-P13
status: Draft
---
# Tasks — SPEC-P13

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; contracts sinh lại sạch diff; fixture validate với schema; i18n vi+en cho key mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → 03 → 04`; `03 → 05 → 06 → 07`; `{04, 07} → 08`; `01 → 09 → 10`; `{08, 10} → 11`; `{06} → 12`; `{06} → 13`; `{10} → 14`; `{06} → 15`; `{04} → 16`; `{11} → 17`; tất cả → 18. IMP: IMP-IO-001, IMP-IO-002, IMP-PIPE-002, IMP-PIPE-009.

## T-P13-01 — Kiểu `SidecarDoc`/`SourceInfo`/`Meta` + sinh `sidecar.schema.json` + fixture v1
- **Refs:** REQ-P13-01, REQ-P13-02, REQ-P13-03, AC-P13-01, `contracts/sidecar.schema.json`
- **Depends:** SPEC-P02 T-P02-02 (params schema), T-P02-04 (sparse)
- **Files:** `crates/literaw-io/src/sidecar/{doc,schema}.rs`, `tools/gen-contracts/src/sidecar.rs`, `crates/literaw-io/tests/fixtures/sidecars/v1/*`
- **Mô tả:** Kiểu `SidecarDoc`/`SourceInfo`/`Meta` + sinh `sidecar.schema.json` + fixture v1.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review schema)
- **Test trước:** TC-UNIT-SIDE-007 (validate fixture + round-trip + không có đường dẫn tuyệt đối)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #42)

## T-P13-02 — Loader: đọc giới hạn, parse, tách trường lạ, lenient params (kẹp), source changed
- **Refs:** REQ-P13-04, REQ-P13-08, REQ-P13-16, REQ-P13-26, AC-P13-02, AC-P13-06, AC-P13-13
- **Depends:** T-P13-01
- **Files:** `crates/literaw-io/src/sidecar/load.rs`, tests
- **Mô tả:** Loader: đọc giới hạn, parse, tách trường lạ, lenient params (kẹp), source changed.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-008, TC-UNIT-SIDE-009, TC-UNIT-SIDE-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #70)

## T-P13-03 — Migration framework + readonly khi bản mới hơn
- **Refs:** REQ-P13-05, REQ-P13-06, AC-P13-03, AC-P13-04, `contracts/migrations.md`
- **Depends:** T-P13-02
- **Files:** `crates/literaw-io/src/sidecar/migrate.rs`, tests (migration giả v1→v2 chỉ trong test)
- **Mô tả:** Migration framework + readonly khi bản mới hơn.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-002, TC-UNIT-SIDE-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #72)

## T-P13-04 — Phục hồi khi hỏng: `.corrupt-<ts>`, thử `.bak`, default
- **Refs:** REQ-P13-07, AC-P13-05
- **Depends:** T-P13-03
- **Files:** `crates/literaw-io/src/sidecar/load.rs`, tests
- **Mô tả:** Phục hồi khi hỏng: `.corrupt-<ts>`, thử `.bak`, default.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #84)

## T-P13-05 — `write_atomic` (tmp ẩn, fsync, MoveFileExW write-through, `.bak`, dọn tmp mồ côi)
- **Refs:** REQ-P13-09, REQ-P13-10, REQ-P13-25, AC-P13-07, AC-P13-19
- **Depends:** T-P13-01
- **Files:** `crates/literaw-io/src/sidecar/write.rs`, tests, `crates/literaw-io/tests/fault_injection.rs`
- **Mô tả:** `write_atomic` (tmp ẩn, fsync, MoveFileExW write-through, `.bak`, dọn tmp mồ côi).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-001, TC-UNIT-SIDE-006, TC-INT-IO-002 (khung process con + `LITERAW_FAULT_POINT`)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #61)

## T-P13-06 — `SidecarWriter` actor: hàng đợi theo path, latest-wins, pool 4, debounce 1 s / max-wait 2 s, flush
- **Refs:** REQ-P13-11, REQ-P13-12, REQ-P13-13, AC-P13-08, AC-P13-09, AC-P13-10
- **Depends:** T-P13-05
- **Files:** `crates/literaw-io/src/sidecar/write.rs`, `crates/literaw-app/src/session/edit_session.rs` (gọi submit/flush), `crates/literaw-app/src/main.rs` (flush khi thoát), tests (clock giả)
- **Mô tả:** `SidecarWriter` actor: hàng đợi theo path, latest-wins, pool 4, debounce 1 s / max-wait 2 s, flush.
- **Routing:** model=opus · effort=high · agent=implementer-rust (đồng thời + thời gian)
- **Test trước:** TC-UNIT-SIDE-010, TC-INT-IO-001, TC-INT-IO-016
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #82)

## T-P13-07 — Retry/backoff + state `unsaved` + event `dev://sidecar-state` + key i18n `common.sidecar.*`
- **Refs:** REQ-P13-14, AC-P13-11, spec §6
- **Depends:** T-P13-06, SPEC-F04 T-F04-05 (event)
- **Files:** `crates/literaw-io/src/sidecar/write.rs`, `crates/literaw-app/src/session/events.rs`, `locales/vi.json`, `locales/en.json`, tests
- **Mô tả:** Retry/backoff + state `unsaved` + event `dev://sidecar-state` + key i18n `common.sidecar.*`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust + i18n-translator (nội dung vi)
- **Test trước:** TC-INT-IO-004 (read-only dir, đĩa đầy giả lập, share mất)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #199)

## T-P13-08 — Nối session: open → load → EditSession; close → flush; trạng thái readonly chặn mutation
- **Refs:** REQ-P13-06, REQ-P13-12, AC-P13-04, AC-P13-22
- **Depends:** T-P13-04, T-P13-07, SPEC-P02 T-P02-05
- **Files:** `crates/literaw-app/src/session/{open,close}.rs`, tests
- **Mô tả:** Nối session: open → load → EditSession; close → flush; trạng thái readonly chặn mutation.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IO-002 (kill -9 khi kéo slider: ≤ 2 s), TC-UNIT-SIDE-003 (mutation → E_SIDECAR_NEWER)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #233)

## T-P13-09 — `PatchOp` + `apply_ops(verify_old)` + inverse + sinh ops từ `ParamChange`
- **Refs:** REQ-P13-17, `contracts/sidecar_types.rs`
- **Depends:** T-P13-01
- **Files:** `crates/literaw-io/src/sidecar/history.rs` (phần patch), tests
- **Mô tả:** `PatchOp` + `apply_ops(verify_old)` + inverse + sinh ops từ `ParamChange`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** proptest `apply(inverse(ops)) ∘ apply(ops) = id`, `old` lệch → Err không áp một phần (TC-UNIT-SIDE-013 phần ops)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #71)

## T-P13-10 — `History`: record/coalesce 800 ms/drop no-op/undo/redo/goto/cắt nhánh/ngân sách 16 MB/persisted(n)
- **Refs:** REQ-P13-17, REQ-P13-18, REQ-P13-20, AC-P13-14, AC-P13-16
- **Depends:** T-P13-09
- **Files:** `crates/literaw-io/src/sidecar/history.rs`, tests
- **Mô tả:** `History`: record/coalesce 800 ms/drop no-op/undo/redo/goto/cắt nhánh/ngân sách 16 MB/persisted(n).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-005, TC-UNIT-SIDE-013 (model-based)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #80)

## T-P13-11 — IPC History: `dev_undo/redo/history_list/history_goto` + `dev://history-changed`
- **Refs:** REQ-P13-19, AC-P13-15
- **Depends:** T-P13-08, T-P13-10
- **Files:** `crates/literaw-app/src/session/history_commands.rs`, tests
- **Mô tả:** IPC History: `dev_undo/redo/history_list/history_goto` + `dev://history-changed`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-013 (qua session), TC-PERF-SIDE-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #244)

## T-P13-12 — Khóa mềm `.lock` + heartbeat + tiếp quản
- **Refs:** REQ-P13-15, AC-P13-12
- **Depends:** T-P13-06
- **Files:** `crates/literaw-io/src/sidecar/lock.rs`, tests
- **Mô tả:** Khóa mềm `.lock` + heartbeat + tiếp quản.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-011
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #95)

## T-P13-13 — Thư mục dự phòng `%LOCALAPPDATA%/LiteRAW/sidecars/` (Optional)
- **Refs:** REQ-P13-24, AC-P13-11
- **Depends:** T-P13-06
- **Files:** `crates/literaw-io/src/sidecar/{write,load}.rs`, tests
- **Mô tả:** Thư mục dự phòng `%LOCALAPPDATA%/LiteRAW/sidecars/` (Optional).
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-IO-004 (nhánh lưu dự phòng + mở lại)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** In Progress — đã có `write_fallback` / `load_with_fallback` + test `tests/sidecar_fallback.rs`; chưa chạy local (thiếu cmake/zlib/jpeg để build libraw-sys), chờ CI xác nhận.

## T-P13-14 — Snapshot CRUD + restore là entry History + "Về ảnh gốc"
- **Refs:** REQ-P13-21, REQ-P13-22, AC-P13-17
- **Depends:** T-P13-10
- **Files:** `crates/literaw-io/src/sidecar/snapshot.rs`, `crates/literaw-app/src/session/history_commands.rs`, tests
- **Mô tả:** Snapshot CRUD + restore là entry History + "Về ảnh gốc".
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-014
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #100)

## T-P13-15 — API meta cho thư viện + đổi tên/di chuyển/xóa sidecar cùng ảnh
- **Refs:** REQ-P13-23, AC-P13-18
- **Depends:** T-P13-06
- **Files:** `crates/literaw-io/src/sidecar/mod.rs` (`update_meta`, `on_image_renamed`, `on_image_trashed`), tests
- **Mô tả:** API meta cho thư viện + đổi tên/di chuyển/xóa sidecar cùng ảnh.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-015
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #108)

## T-P13-16 — Fuzz loader + apply_ops; benchmark load/ghi/sync 200
- **Refs:** REQ-P13-26, AC-P13-20, AC-P13-21, spec §5
- **Depends:** T-P13-04
- **Files:** `crates/literaw-io/fuzz/fuzz_targets/{sidecar_load,apply_ops}.rs`, `crates/literaw-io/benches/sidecar.rs`, `.github/workflows/fuzz.yml` (thêm target)
- **Mô tả:** Fuzz loader + apply_ops; benchmark load/ghi/sync 200.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-UNIT-SIDE-016, TC-PERF-SIDE-001, TC-PERF-SIDE-003, TC-INT-IO-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** In Progress (PR #127; chờ: chạy fuzz, đo ngân sách ghi/sync trên Tier B)

## T-P13-17 — Model-based test IPC undo/redo 500 thao tác (UI store ↔ core) — nhận ủy quyền từ SPEC-F04
- **Refs:** AC-P13-15, TC-INT-IPC-012, TC-UNIT-UI-004
- **Depends:** T-P13-11, SPEC-F04 T-F04-08 (client TS + mock)
- **Files:** `ui/tests/contract/history.model.test.ts`, `crates/literaw-app/tests/history_ipc.rs`
- **Mô tả:** Model-based test IPC undo/redo 500 thao tác (UI store ↔ core) — nhận ủy quyền từ SPEC-F04.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-INT-IPC-012, TC-UNIT-UI-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #249)

## T-P13-18 — Verification + RTM + CHG đề xuất (06 §1–2, NFR-030, TC-UNIT-SIDE-004)
- **Refs:** mọi AC-P13-*, Q-P13-01…10
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-P13-sidecar-history/verification.md`, `docs/03-requirements/04_RTM.md`, `specs/changes/CHG-<n>-sidecar-history-limits.md`
- **Mô tả:** Verification + RTM + CHG đề xuất (06 §1–2, NFR-030, TC-UNIT-SIDE-004).
- **Routing:** model=sonnet · effort=low
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #767)
- **Chi phí agent (ghi sau):** tokens/thời gian

## T-P13-CHG2-01 — Schema v2/v3: `face_ref`, `ai`, `$id`, kiểu Rust, migrations.md (CHG-002/004/006)
- **Refs:** REQ-P13-27, -28, -31, -32, -36, -37, -39, AC-P13-24
- **Depends:** T-P13-01, SPEC-P02 T-P02-CHG1-02 (`params/2.json`)
- **Files:** `contracts/sidecar.schema.json`, `contracts/sidecar_types.rs`, `contracts/migrations.md`
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIDE-007, TC-UNIT-SIDE-022
- **Trạng thái:** Done (PR #53)

## T-P13-CHG2-02 — `migrate_v1_to_v2` + `migrate_v2_to_v3` + fixture + `insta` + proptest (CHG-002/004/006)
- **Refs:** REQ-P13-34, -35, -38, AC-P13-03, AC-P13-25
- **Depends:** T-P13-CHG2-01
- **Files:** `crates/literaw-io/src/sidecar/migrate.rs`, `crates/literaw-io/tests/fixtures/sidecars/{v1,v2,v3}/*`
- **Routing:** model=sonnet · effort=high (fixture: haiku)
- **Test trước:** TC-UNIT-SIDE-016, -020, -023, -024
- **Trạng thái:** Done (PR #67)

## T-P13-CHG2-03 — `FaceRefResolver` (faceId/IoU/`unbound`/`legacy:k`) cùng M03/M04 (CHG-002)
- **Refs:** REQ-P13-29, -30, AC-P13-23
- **Depends:** T-P13-CHG2-01, T-M03-08, T-M04-10
- **Files:** `crates/literaw-ai/src/face/` (ghép), `crates/literaw-io/src/sidecar/`
- **Routing:** model=sonnet · effort=medium
- **Test trước:** TC-UNIT-SIDE-021
- **Trạng thái:** Done (PR #743)

## T-P13-CHG2-04 — Đồng bộ `params/2.json`, `ipc-face.md` §4, `mask-format.md` §6 (CHG-002)
- **Refs:** REQ-P13-32
- **Depends:** T-P02-CHG1-02
- **Files:** (tham chiếu chéo — sửa do worker sở hữu P02/M03/M04)
- **Routing:** model=sonnet · effort=low
- **Trạng thái:** Done (PR #48)

## T-P13-CHG4-01 — Rating 0..5 + migrate −1 → reject (CHG-004)
- **Refs:** REQ-P13-23, -35, AC-P13-18
- **Depends:** T-P13-CHG2-02
- **Files:** `contracts/sidecar.schema.json`, `crates/literaw-io/src/sidecar/{schema,migrate}.rs`
- **Routing:** model=sonnet · effort=low
- **Test trước:** TC-UNIT-SIDE-015, TC-UNIT-SIDE-024
- **Trạng thái:** Done (PR #63)

## T-P13-CHG6-01 — Schema v3 (`heal`, retouch nguyên, enum layer, `meta.context_id`) + migrate v2→v3 + test (CHG-006)
- **Refs:** REQ-P13-36…40, AC-P13-26
- **Depends:** T-P13-CHG2-02, SPEC-M06 `heal.schema.json`
- **Files:** `contracts/sidecar.schema.json`, `crates/literaw-io/src/sidecar/{schema,migrate}.rs`
- **Routing:** model=sonnet · effort=medium
- **Test trước:** TC-UNIT-SIDE-025
- **Trạng thái:** Done (PR #69)

## T-P13-CHG8-01 — `meta.last_batch_id`, `apply_batch_patch`, `undo_batch`, schema + test (CHG-008)
- **Refs:** REQ-P13-41, -42, AC-P13-27
- **Depends:** T-P13-06
- **Files:** `contracts/sidecar.schema.json`, `crates/literaw-io/src/sidecar/mod.rs`
- **Routing:** model=sonnet · effort=medium
- **Test trước:** TC-UNIT-SIDE-026 (round-trip, giữ trường lạ, loader cũ bỏ qua)
- **Trạng thái:** Done (PR #98)
