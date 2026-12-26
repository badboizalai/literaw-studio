---
id: TASKS-P02
spec: SPEC-P02
status: Draft
---
# Tasks — SPEC-P02

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; contracts sinh lại + `git diff --exit-code` sạch; i18n vi+en cho key mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → 03`; `01 → 04 → 05 → 06`; `02 → 07 → 08`; `{04, 08} → 09 → 10 → 11`; `{09} → 12`; `{10, 11} → 13`; `{05, 13} → 14`; `13 → 15`; `{03, 05} → 16`; tất cả → 17. Sau áp CHG: `07 → 18 → {19, 20}`; `08 → {21, 22}`; `22 → 23`; `02 → 24`. IMP: IMP-FND-007, IMP-PIPE-001, -003, -004, -005, -010.

## T-P02-01 — Sections `DevelopParams` + defaults_for + validate (range/NaN/constraints)
- **Refs:** REQ-P02-02, REQ-P02-07, REQ-P02-22, `contracts/params.schema.json`, `contracts/params_types.rs`
- **Depends:** SPEC-F00
- **Files:** `crates/literaw-core/src/params/{mod,validate}.rs`, tests
- **Mô tả:** Sections `DevelopParams` + defaults_for + validate (range/NaN/constraints).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus review hợp đồng)
- **Test trước:** TC-UNIT-PARAM-004 (phần validate: path lỗi đầu tiên, NaN, curve x tăng, crop bounds, maxItems)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #12)

## T-P02-02 — Sinh `params.schema.json` bằng schemars 2020-12 + `x-literaw` + diff với contract
- **Refs:** REQ-P02-01, REQ-P02-02, REQ-P02-03, AC-P02-01
- **Depends:** T-P02-01, SPEC-F04 T-F04-04 (gen-contracts)
- **Files:** `crates/literaw-core/src/params/mod.rs` (extend), `tools/gen-contracts/src/params.rs`, `contracts/params.schema.json` (bản sinh), CI step
- **Mô tả:** Spike 0,5 ngày schemars `extend` trên `$ref`; post-process `$id`; so ngữ nghĩa với bản đề xuất trong spec (chênh lệch → cập nhật spec qua review).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-001
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #36)

## T-P02-03 — Kiểm i18n của `x-literaw.i18n` + danh sách key chờ
- **Refs:** REQ-P02-02, AC-P02-02, `contracts/path-to-node.md §3`
- **Depends:** T-P02-02, SPEC-F05 T-F05-02 (i18n-check lõi)
- **Files:** `tools/i18n-check/src/params_keys.ts` (hoặc rule Rust trong gen-contracts), CI
- **Mô tả:** Kiểm i18n của `x-literaw.i18n` + danh sách key chờ.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-PARAM-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #44)

## T-P02-04 — Sparse to/from JSON + canonical bytes + `params_hash`
- **Refs:** REQ-P02-04, REQ-P02-05, AC-P02-03, AC-P02-04
- **Depends:** T-P02-01
- **Files:** `crates/literaw-core/src/params/{sparse,canonical}.rs`, tests, benches
- **Mô tả:** Sparse to/from JSON + canonical bytes + `params_hash`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-003, TC-UNIT-PIPE-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #20)

## T-P02-05 — `ParamStore` (merge patch RFC 7396, diff, reset) + `EditSession` actor + `dev_get/set/reset_params`
- **Refs:** REQ-P02-06, REQ-P02-07, REQ-P02-08, AC-P02-05, AC-P02-06
- **Depends:** T-P02-04, SPEC-F04 T-F04-03 (ipc_guard), T-F04-05 (event phiên)
- **Files:** `crates/literaw-core/src/params/{merge_patch,store}.rs`, `crates/literaw-app/src/session/{edit_session,commands}.rs`, tests
- **Mô tả:** `ParamStore` (merge patch RFC 7396, diff, reset) + `EditSession` actor + `dev_get/set/reset_params`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-004 (proptest apply/diff, nguyên tử), TC-UNIT-PARAM-005, TC-INT-IPC-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #222)

## T-P02-06 — `dev_param_catalog` + store UI theo `paramsVersion`
- **Refs:** REQ-P02-21, AC-P02-17
- **Depends:** T-P02-05, SPEC-F05 T-F05-12 (Slider tooltip TT-07)
- **Files:** `crates/literaw-core/src/params/meta.rs`, `crates/literaw-app/src/session/commands.rs`, `ui/src/lib/params/{catalog,store}.ts`, tests (Rust + Vitest)
- **Mô tả:** `dev_param_catalog` + store UI theo `paramsVersion`.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-PARAM-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #286)

## T-P02-07 — `NodeRegistry` N00–N20 (+N10D) + `PipelineGraph` (topo, cycle, raw/export filter)
- **Refs:** REQ-P02-09, REQ-P02-22, AC-P02-07, AC-P02-19
- **Depends:** T-P02-02
- **Files:** `crates/literaw-core/src/graph/{registry,graph}.rs`, tests
- **Mô tả:** `NodeRegistry` N00–N20 (+N10D) + `PipelineGraph` (topo, cycle, raw/export filter).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-006, TC-UNIT-PIPE-013
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #49)

## T-P02-08 — `PathToNodeMap` sinh từ schema + `first_dirty`
- **Refs:** REQ-P02-10, REQ-P02-11
- **Depends:** T-P02-07
- **Files:** `crates/literaw-core/src/graph/path_map.rs`, tests
- **Mô tả:** `PathToNodeMap` sinh từ schema + `first_dirty`.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-008 (mọi lá có node; `/lens/distortion`→N17; khớp bảng path-to-node §1)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #65)

## T-P02-09 — `cache_key` + `RenderCtx` + `NodeCache` LRU bytes/ưu tiên + `CacheBudget::detect`
- **Refs:** REQ-P02-12, REQ-P02-13, AC-P02-09, AC-P02-10
- **Depends:** T-P02-04, T-P02-08
- **Files:** `crates/literaw-core/src/graph/cache.rs`, tests, benches
- **Mô tả:** `cache_key` + `RenderCtx` + `NodeCache` LRU bytes/ưu tiên + `CacheBudget::detect`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-003, TC-UNIT-PIPE-009, TC-PERF-PIPE-002 (lookup)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #83)

## T-P02-10 — `NodeExec` + CPU reference executor + node mock + span `node`
- **Refs:** REQ-P02-11, REQ-P02-18, REQ-P02-19, AC-P02-08, AC-P02-15
- **Depends:** T-P02-09, SPEC-F06 T-F06-04
- **Files:** `crates/literaw-core/src/graph/{exec_cpu,mock_nodes}.rs`, tests
- **Mô tả:** `NodeExec` + CPU reference executor + node mock + span `node`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-001, TC-UNIT-PIPE-002, TC-INT-PIPE-013, TC-INT-PIPE-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #149)

## T-P02-11 — `RenderScheduler`: generation, latest-wins, cancel token ở biên tile/pass
- **Refs:** REQ-P02-14, REQ-P02-15, AC-P02-11, AC-P02-12
- **Depends:** T-P02-10
- **Files:** `crates/literaw-core/src/graph/scheduler.rs`, tests
- **Mô tả:** `RenderScheduler`: generation, latest-wins, cancel token ở biên tile/pass.
- **Routing:** model=opus · effort=high · agent=implementer-rust (đồng thời/hủy — rủi ro race)
- **Test trước:** TC-UNIT-PIPE-010, TC-UNIT-PIPE-011, TC-INT-IPC-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #160)

## T-P02-12 — Golden harness dùng CPU reference executor (cho P03–P10)
- **Refs:** REQ-P02-18
- **Depends:** T-P02-10
- **Files:** `crates/literaw-testkit/src/golden.rs`, docs trong `crates/literaw-testkit/README.md`
- **Mô tả:** Golden harness dùng CPU reference executor (cho P03–P10).
- **Routing:** model=sonnet · effort=low · agent=test-writer
- **Test trước:** self-test harness với node mock (ảnh nhỏ 64², hash + ΔE tolerance API)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #163)

## T-P02-13 — Chất lượng interactive/settled + settle timer 120 ms + `dev://render-state` mở rộng
- **Refs:** REQ-P02-16, AC-P02-13
- **Depends:** T-P02-10, T-P02-11
- **Files:** `crates/literaw-core/src/graph/scheduler.rs`, `crates/literaw-app/src/session/edit_session.rs`, tests (clock giả)
- **Mô tả:** Chất lượng interactive/settled + settle timer 120 ms + `dev://render-state` mở rộng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-012
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #162)

## T-P02-14 — Nối IPC slider → scheduler: throttle/latest-wins end-to-end
- **Refs:** REQ-P02-06, REQ-P02-14, AC-P02-11
- **Depends:** T-P02-05, T-P02-13, SPEC-F04 T-F04-08 (throttleLatest)
- **Files:** `crates/literaw-app/src/session/edit_session.rs`, `crates/literaw-app/tests/slider_flood.rs`
- **Mô tả:** Nối IPC slider → scheduler: throttle/latest-wins end-to-end.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IPC-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #475)

## T-P02-15 — Degrade khi OOM/alloc fail + `dev://degraded`
- **Refs:** REQ-P02-17, AC-P02-14
- **Depends:** T-P02-13
- **Files:** `crates/literaw-core/src/graph/{scheduler,cache}.rs`, tests (allocator lỗi giả lập)
- **Mô tả:** Degrade khi OOM/alloc fail + `dev://degraded`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-015
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #166)

## T-P02-16 — Benchmark patch path/hash/cache + soak 500 session
- **Refs:** REQ-P02-20, AC-P02-16, AC-P02-18, spec §5
- **Depends:** T-P02-05, T-P02-09
- **Files:** `crates/literaw-core/benches/params.rs`, `bench/soak_sessions/`
- **Mô tả:** Benchmark patch path/hash/cache + soak 500 session.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-PIPE-001, TC-PERF-PIPE-002, TC-PERF-PIPE-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #293)

## T-P02-17 — Verification + RTM + cập nhật tài liệu mâu thuẫn (CHG đề xuất)
- **Refs:** mọi AC-P02-*, Q-P02-01…11
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-P02-processing-graph-params/verification.md`, `docs/03-requirements/04_RTM.md`, `specs/changes/CHG-<n>-params-source-of-truth.md` (đề xuất sửa 01_REPO_STRUCTURE/IMP-FND-007/01_ARCH §6.1)
- **Mô tả:** Verification + RTM + cập nhật tài liệu mâu thuẫn (CHG đề xuất).
- **Routing:** model=sonnet · effort=low
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #504)
- **Chi phí agent (ghi sau):** tokens/thời gian

## T-P02-18 — Khung nút phụ A01–A04 + `AiCachePort` + `NodeId` mở rộng + cạnh A04→N14/N15 (CHG-001)
- **Refs:** REQ-P02-23, REQ-P02-24, REQ-P02-26, REQ-P02-28, REQ-P02-30, AC-P02-20
- **Depends:** T-P02-07
- **Files:** `crates/literaw-core/src/graph/{registry,graph,cache}.rs`, `contracts/graph_types.rs`, `contracts/path-to-node.md`, tests
- **Mô tả:** Cập nhật `graph_types.rs` (`NodeId` regex, `NodeDesc` A*, `AiCachePort`, `CacheKey` biến thể analysis) + `path-to-node.md` (bảng, topo, dirty); executor khung A01–A04 (mock) trong CPU reference executor để M03/M04 gắn thật (liên kết T-M03-08, T-M04-09). (T-P02-CHG1-01, -04)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-020, TC-UNIT-PIPE-021, TC-INT-PIPE-020, TC-UNIT-PIPE-006/-008/-009 (mở rộng)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #68)

## T-P02-19 — Section `ai` trong params + `PathToNodeMap` A* + dirty A01 (CHG-001, CHG-002)
- **Refs:** REQ-P02-25, REQ-P02-31, REQ-P02-03
- **Depends:** T-P02-18
- **Files:** `crates/literaw-core/src/params/`, `contracts/{params_types.rs,params.schema.json,params.d.ts}` (sinh bằng `gen-contracts`)
- **Mô tả:** Thêm section `ai` (`ai.face`, `ai.parsing`), envelope `heal`, `PARAMS_SCHEMA_VERSION` = 2 (đồng bộ T-P13-CHG2-04), sinh lại contracts. (T-P02-CHG1-02)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-001, TC-UNIT-PIPE-020
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #74)

## T-P02-20 — VRAM ủy quyền M02, mask rỗng khi chưa sẵn sàng, span A* (CHG-001)
- **Refs:** REQ-P02-27, REQ-P02-29, REQ-P02-32, AC-P02-21
- **Depends:** T-P02-18, SPEC-M02
- **Files:** `crates/literaw-core/src/graph/{scheduler,cache}.rs`, tests
- **Mô tả:** `RenderRequest{kind: Analysis}`, miss có chủ đích khi `models.lock` đổi, `dev://degraded{ai_cpu_fallback}`, span `node` có trường `model`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-021, TC-INT-PIPE-015 (mở rộng)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #464)

## T-P02-21 — Giai đoạn H ở N04: sections con, key ext, dirty (CHG-003)
- **Refs:** REQ-P02-33, REQ-P02-34, REQ-P02-35, REQ-P02-36, REQ-P02-37, AC-P02-22
- **Depends:** T-P02-08
- **Files:** `contracts/{path-to-node.md,params.schema.json,graph_types.rs}`, `crates/literaw-core/src/graph/registry.rs`, `crates/literaw-core/src/params/canonical.rs`, tests
- **Mô tả:** `params_hash` theo section con; `x-literaw.node` của `/exposure/hl_reconstruct` = N04; bump `impl_version` N04/N07. Liên kết T-P03-xx (hook H trong `DemosaicNode`, đóng Q-P03-05), T-P05-xx (`HighlightStage`). (T-P02-CHG3-01, -02)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-022, TC-INT-PIPE-021, TC-UNIT-PIPE-001/-002/-009 (mở rộng)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #79)

## T-P02-22 — N04N denoise sau demosaic, TCA ở N17, N10D chính thức (CHG-005)
- **Refs:** REQ-P02-38, REQ-P02-39, REQ-P02-10, AC-P02-23
- **Depends:** T-P02-08
- **Files:** `contracts/{path-to-node.md,params.schema.json,graph_types.rs}`, `crates/literaw-core/src/graph/registry.rs`, tests
- **Mô tả:** Sửa bảng node/topo/dirty map; `/denoise/*` → N04N, `/lens/ca*` → N17; N03 bỏ trống; bump `impl_version` N02/N04N/N17. Mở khoá T-P09-08, T-P10-13; liên kết T-P03-CHG5-01. (T-P02-CHG5-01)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-022 (denoise → N04 hit), TC-UNIT-PIPE-023 (`lens.ca` dirty N17)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #81)

## T-P02-23 — N04R heal + dirty theo op (CHG-006)
- **Refs:** REQ-P02-40, REQ-P02-41, AC-P02-23
- **Depends:** T-P02-22
- **Files:** `contracts/{path-to-node.md,params.schema.json,graph_types.rs}`, `crates/literaw-core/src/graph/registry.rs`, tests
- **Mô tả:** Node N04R, `/heal/*` → N04R, dirty theo op (chồng lấn phía sau), mẫu `NodeId` có `[DNR]`; liên kết M06 `heal_types.rs`. (T-P02-CHG6-01)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-024 (dirty theo op), TC-INT-PIPE-023 (N04R hit khi đổi từ N05 trở xuống)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #96)

## T-P02-24 — `AmountRule` mới + `look.skin_protect_scope` (CHG-007)
- **Refs:** REQ-P02-42, REQ-P02-43, REQ-P02-02, AC-P02-24
- **Depends:** T-P02-02
- **Files:** `contracts/{params_types.rs,params.d.ts,params.schema.json}`, `crates/literaw-core/src/params/`, tests
- **Mô tả:** `AmountRule` thêm `lerp_mired`, `lerp_polar`, `discrete`; alias đọc `none`; trường `look.skin_protect_scope` mặc định `lut`; sinh lại schema/types. (T-P02-CHG7-01)
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARAM-007 (alias `none`), TC-UNIT-PARAM-008 (scope mặc định/validate/cache key N13)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #64)
