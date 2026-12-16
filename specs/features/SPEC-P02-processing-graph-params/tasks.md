---
id: TASKS-P02
spec: SPEC-P02
status: Draft
---
# Tasks — SPEC-P02

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; contracts sinh lại + `git diff --exit-code` sạch; i18n vi+en cho key mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → 03`; `01 → 04 → 05 → 06`; `02 → 07 → 08`; `{04, 08} → 09 → 10 → 11`; `{09} → 12`; `{10, 11} → 13`; `{05, 13} → 14`; `13 → 15`; `{03, 05} → 16`; tất cả → 17. IMP: IMP-FND-007, IMP-PIPE-001, -003, -004, -005, -010.

## T-P02-01 — Sections `DevelopParams` + defaults_for + validate (range/NaN/constraints)
- **Refs:** REQ-P02-02, REQ-P02-07, REQ-P02-22, `contracts/params.schema.json`, `contracts/params_types.rs`
- **Depends:** SPEC-F00
- **Files:** `crates/literaw-core/src/params/{mod,validate}.rs`, tests
- **Mô tả:** Sections `DevelopParams` + defaults_for + validate (range/NaN/constraints).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review hợp đồng)
- **Test trước:** TC-UNIT-PARAM-004 (phần validate: path lỗi đầu tiên, NaN, curve x tăng, crop bounds, maxItems)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-02 — Sinh `params.schema.json` bằng schemars 2020-12 + `x-literaw` + diff với contract
- **Refs:** REQ-P02-01, REQ-P02-02, REQ-P02-03, AC-P02-01
- **Depends:** T-P02-01, SPEC-F04 T-F04-04 (gen-contracts)
- **Files:** `crates/literaw-core/src/params/mod.rs` (extend), `tools/gen-contracts/src/params.rs`, `contracts/params.schema.json` (bản sinh), CI step
- **Mô tả:** Spike 0,5 ngày schemars `extend` trên `$ref`; post-process `$id`; so ngữ nghĩa với bản đề xuất trong spec (chênh lệch → cập nhật spec qua review).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-001
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-03 — Kiểm i18n của `x-literaw.i18n` + danh sách key chờ
- **Refs:** REQ-P02-02, AC-P02-02, `contracts/path-to-node.md §3`
- **Depends:** T-P02-02, SPEC-F05 T-F05-02 (i18n-check lõi)
- **Files:** `tools/i18n-check/src/params_keys.ts` (hoặc rule Rust trong gen-contracts), CI
- **Mô tả:** Kiểm i18n của `x-literaw.i18n` + danh sách key chờ.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-PARAM-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-04 — Sparse to/from JSON + canonical bytes + `params_hash`
- **Refs:** REQ-P02-04, REQ-P02-05, AC-P02-03, AC-P02-04
- **Depends:** T-P02-01
- **Files:** `crates/literaw-core/src/params/{sparse,canonical}.rs`, tests, benches
- **Mô tả:** Sparse to/from JSON + canonical bytes + `params_hash`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-003, TC-UNIT-PIPE-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-05 — `ParamStore` (merge patch RFC 7396, diff, reset) + `EditSession` actor + `dev_get/set/reset_params`
- **Refs:** REQ-P02-06, REQ-P02-07, REQ-P02-08, AC-P02-05, AC-P02-06
- **Depends:** T-P02-04, SPEC-F04 T-F04-03 (ipc_guard), T-F04-05 (event phiên)
- **Files:** `crates/literaw-core/src/params/{merge_patch,store}.rs`, `crates/literaw-app/src/session/{edit_session,commands}.rs`, tests
- **Mô tả:** `ParamStore` (merge patch RFC 7396, diff, reset) + `EditSession` actor + `dev_get/set/reset_params`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-004 (proptest apply/diff, nguyên tử), TC-UNIT-PARAM-005, TC-INT-IPC-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-06 — `dev_param_catalog` + store UI theo `paramsVersion`
- **Refs:** REQ-P02-21, AC-P02-17
- **Depends:** T-P02-05, SPEC-F05 T-F05-12 (Slider tooltip TT-07)
- **Files:** `crates/literaw-core/src/params/meta.rs`, `crates/literaw-app/src/session/commands.rs`, `ui/src/lib/params/{catalog,store}.ts`, tests (Rust + Vitest)
- **Mô tả:** `dev_param_catalog` + store UI theo `paramsVersion`.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-PARAM-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-07 — `NodeRegistry` N00–N20 (+N10D) + `PipelineGraph` (topo, cycle, raw/export filter)
- **Refs:** REQ-P02-09, REQ-P02-22, AC-P02-07, AC-P02-19
- **Depends:** T-P02-02
- **Files:** `crates/literaw-core/src/graph/{registry,graph}.rs`, tests
- **Mô tả:** `NodeRegistry` N00–N20 (+N10D) + `PipelineGraph` (topo, cycle, raw/export filter).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-006, TC-UNIT-PIPE-013
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-08 — `PathToNodeMap` sinh từ schema + `first_dirty`
- **Refs:** REQ-P02-10, REQ-P02-11
- **Depends:** T-P02-07
- **Files:** `crates/literaw-core/src/graph/path_map.rs`, tests
- **Mô tả:** `PathToNodeMap` sinh từ schema + `first_dirty`.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-008 (mọi lá có node; `/lens/distortion`→N17; khớp bảng path-to-node §1)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-09 — `cache_key` + `RenderCtx` + `NodeCache` LRU bytes/ưu tiên + `CacheBudget::detect`
- **Refs:** REQ-P02-12, REQ-P02-13, AC-P02-09, AC-P02-10
- **Depends:** T-P02-04, T-P02-08
- **Files:** `crates/literaw-core/src/graph/cache.rs`, tests, benches
- **Mô tả:** `cache_key` + `RenderCtx` + `NodeCache` LRU bytes/ưu tiên + `CacheBudget::detect`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-003, TC-UNIT-PIPE-009, TC-PERF-PIPE-002 (lookup)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-10 — `NodeExec` + CPU reference executor + node mock + span `node`
- **Refs:** REQ-P02-11, REQ-P02-18, REQ-P02-19, AC-P02-08, AC-P02-15
- **Depends:** T-P02-09, SPEC-F06 T-F06-04
- **Files:** `crates/literaw-core/src/graph/{exec_cpu,mock_nodes}.rs`, tests
- **Mô tả:** `NodeExec` + CPU reference executor + node mock + span `node`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-001, TC-UNIT-PIPE-002, TC-INT-PIPE-013, TC-INT-PIPE-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-11 — `RenderScheduler`: generation, latest-wins, cancel token ở biên tile/pass
- **Refs:** REQ-P02-14, REQ-P02-15, AC-P02-11, AC-P02-12
- **Depends:** T-P02-10
- **Files:** `crates/literaw-core/src/graph/scheduler.rs`, tests
- **Mô tả:** `RenderScheduler`: generation, latest-wins, cancel token ở biên tile/pass.
- **Routing:** model=opus · effort=high · agent=implementer-rust (đồng thời/hủy — rủi ro race)
- **Test trước:** TC-UNIT-PIPE-010, TC-UNIT-PIPE-011, TC-INT-IPC-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-12 — Golden harness dùng CPU reference executor (cho P03–P10)
- **Refs:** REQ-P02-18
- **Depends:** T-P02-10
- **Files:** `crates/literaw-testkit/src/golden.rs`, docs trong `crates/literaw-testkit/README.md`
- **Mô tả:** Golden harness dùng CPU reference executor (cho P03–P10).
- **Routing:** model=sonnet · effort=low · agent=test-writer
- **Test trước:** self-test harness với node mock (ảnh nhỏ 64², hash + ΔE tolerance API)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-13 — Chất lượng interactive/settled + settle timer 120 ms + `dev://render-state` mở rộng
- **Refs:** REQ-P02-16, AC-P02-13
- **Depends:** T-P02-10, T-P02-11
- **Files:** `crates/literaw-core/src/graph/scheduler.rs`, `crates/literaw-app/src/session/edit_session.rs`, tests (clock giả)
- **Mô tả:** Chất lượng interactive/settled + settle timer 120 ms + `dev://render-state` mở rộng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-14 — Nối IPC slider → scheduler: throttle/latest-wins end-to-end
- **Refs:** REQ-P02-06, REQ-P02-14, AC-P02-11
- **Depends:** T-P02-05, T-P02-13, SPEC-F04 T-F04-08 (throttleLatest)
- **Files:** `crates/literaw-app/src/session/edit_session.rs`, `crates/literaw-app/tests/slider_flood.rs`
- **Mô tả:** Nối IPC slider → scheduler: throttle/latest-wins end-to-end.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IPC-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-15 — Degrade khi OOM/alloc fail + `dev://degraded`
- **Refs:** REQ-P02-17, AC-P02-14
- **Depends:** T-P02-13
- **Files:** `crates/literaw-core/src/graph/{scheduler,cache}.rs`, tests (allocator lỗi giả lập)
- **Mô tả:** Degrade khi OOM/alloc fail + `dev://degraded`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-015
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-16 — Benchmark patch path/hash/cache + soak 500 session
- **Refs:** REQ-P02-20, AC-P02-16, AC-P02-18, spec §5
- **Depends:** T-P02-05, T-P02-09
- **Files:** `crates/literaw-core/benches/params.rs`, `bench/soak_sessions/`
- **Mô tả:** Benchmark patch path/hash/cache + soak 500 session.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-PIPE-001, TC-PERF-PIPE-002, TC-PERF-PIPE-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P02-17 — Verification + RTM + cập nhật tài liệu mâu thuẫn (CHG đề xuất)
- **Refs:** mọi AC-P02-*, Q-P02-01…11
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-P02-processing-graph-params/verification.md`, `docs/03-requirements/04_RTM.md`, `specs/changes/CHG-<n>-params-source-of-truth.md` (đề xuất sửa 01_REPO_STRUCTURE/IMP-FND-007/01_ARCH §6.1)
- **Mô tả:** Verification + RTM + cập nhật tài liệu mâu thuẫn (CHG đề xuất).
- **Routing:** model=sonnet · effort=low
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian
