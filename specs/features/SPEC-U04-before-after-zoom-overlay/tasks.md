---
id: TASKS-U04
spec: SPEC-U04
status: Draft
---
# Tasks — SPEC-U04

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`, `cargo nextest` nếu có Rust); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check`, `cargo fmt`, `clippy -D warnings` sạch; key i18n vi + en cùng PR; mọi control mới có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 05}`; `03 → 04`; `{02, 04} → 06 → 07`; `05 → {08, 09}`; `07 → 10`; tất cả → 11 → 12.
IMP liên quan: IMP-UI-003, IMP-UI-010.

## T-U04-01 — Spike: upload texture + present trên WebView2 theo mode sink F02
- **Refs:** REQ-U04-23, AC-U04-17, NFR-004
- **Depends:** T-P11-15
- **Files:** `spikes/u04-present/**` (trên `main`, CHG-014), `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Đo nhận khung → present (2560×1440 RGBA8) với SharedBuffer và `literaw://frame` trên Tier B/C; so `texSubImage2D` vs `createImageBitmap`. Quyết định đường upload.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** n/a (spike) — script đo xuất JSON
- **DoD:**
  - [ ] Số đo vào verification §2
  - [ ] Không merge vào `main`
- **Trạng thái:** Todo

## T-U04-02 — `transform.ts` + `zoom.ts` thuần (zoom quanh điểm, preset, bậc, kẹp pan, round-trip)
- **Refs:** REQ-U04-02, REQ-U04-03, REQ-U04-04, REQ-U04-07, AC-U04-02, AC-U04-03, AC-U04-05
- **Depends:** T-U04-01
- **Files:** `ui/src/lib/canvas/{transform.ts,zoom.ts}`, `ui/tests/canvas/transform.test.ts`, `ui/tests/canvas/zoom.test.ts`
- **Mô tả:** Hàm thuần theo `contracts/view_types.ts` và `canvas-layers.md` §4; 100 % theo DPR.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-002 (100 % = 1 px thiết bị), TC-UNIT-VIEW-003 (Z giữ điểm), TC-UNIT-VIEW-005 (kẹp pan)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-03 — `ImageCanvas.svelte` WebGL2: nhận khung, lọc gen/session, vẽ theo transform, mất context
- **Refs:** REQ-U04-01, REQ-U04-03, REQ-U04-20, REQ-U04-21, REQ-U04-23, AC-U04-01, AC-U04-15, AC-U04-16, AC-U04-17
- **Depends:** T-U04-02
- **Files:** `ui/src/lib/canvas/{ImageCanvas.svelte,frames.ts}`, `ui/src/lib/canvas/layers/image.glsl`, `ui/tests/canvas/frames.test.ts`, `ui/tests/canvas/imageCanvas.test.ts`, `locales/vi.json`, `locales/en.json` (`view.canvas.aria`, `view.canvas.loading`)
- **Mô tả:** Texture + `roi` + `level`; NEAREST ≥ 100 %; giữ khung cuối khi `dev://degraded`/không có khung > 1 s; `webglcontextrestored`; `aria-label` động.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-001, TC-UNIT-VIEW-014, TC-UNIT-VIEW-015
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-04 — `viewportSync`: `dev_set_viewport` ≤ 1/khung + settle 120 ms; pan chuột/phím/cuộn; điều khiển zoom + thanh trạng thái
- **Refs:** REQ-U04-03, REQ-U04-04, REQ-U04-05, REQ-U04-06, REQ-U04-07, REQ-U04-22, AC-U04-03, AC-U04-04
- **Depends:** T-U04-03
- **Files:** `ui/src/lib/canvas/viewportSync.ts`, `ui/src/lib/canvas/ZoomControls.svelte`, `ui/tests/canvas/viewportSync.test.ts`, `locales/vi.json`, `locales/en.json` (`view.zoom.menu`)
- **Mô tả:** Phím `Z`, `Ctrl+0/1/+/-`, `Space` pan qua ShortcutRegistry U01; báo `zoomPercent` cho `view.status.zoom` (U01); menu zoom dùng `view.zoom.*` (P11).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-004 (≤ 1 lời gọi/khung, settled sau 120 ms)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-05 — `CanvasToolHost` + lớp công cụ + `Space` tạm pan + `wantsUncropped`
- **Refs:** REQ-U04-17, REQ-U04-18, REQ-U04-19, AC-U04-13, AC-U04-14
- **Depends:** T-U04-02
- **Files:** `ui/src/lib/canvas/tools/CanvasToolHost.ts`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/toolHost.test.ts`
- **Mô tả:** Một công cụ hoạt động; chuyển con trỏ → `CanvasPointer` (khung V chuẩn hóa); canvas 2D cho tay nắm; khung P cho Crop (vùng ngoài crop tối 60 %).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-012 (fast-check ≤ 0,5 px ảnh), TC-UNIT-VIEW-013
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-06 — Core: `dev_compare_set` (off/prepare/show, base) + generation Before + `variant` trong `dev://preview-frame`
- **Refs:** REQ-U04-12, REQ-U04-13, AC-U04-09, `contracts/ipc-view.md`
- **Depends:** T-U04-04, T-P11-15, T-P02-11
- **Files:** `crates/literaw-core/src/compare/mod.rs`, `crates/literaw-core/tests/compare.rs`, `crates/literaw-app/src/commands/compare.rs`, `crates/literaw-app/src/events.rs`
- **Mô tả:** `params_before(base)` (defaults ⊕ geometry; hoặc reset retouch/heal); render ưu tiên thấp khi `prepare`; khóa cache theo `ipc-view.md` §3; trường `variant` cộng thêm. Chờ Q-U04-01 duyệt chữ ký.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-VIEW-001 (params_before đúng cho 2 base; cache không vô hiệu khi đổi tone), TC-GOLD-VIEW-001
- **DoD:**
  - [ ] DoD chung
  - [ ] `cargo run -p gen-contracts` cập nhật bindings, diff sạch
- **Trạng thái:** Todo

## T-U04-07 — UI so sánh: giữ `\`, chia đôi `Y`/`Shift+Y`, thanh chia, cạnh nhau (cờ), nhãn, `base`, nhớ theo ảnh
- **Refs:** REQ-U04-08, REQ-U04-09, REQ-U04-10, REQ-U04-11, REQ-U04-14, REQ-U04-22, AC-U04-06, AC-U04-07, AC-U04-08, AC-U04-10
- **Depends:** T-U04-06
- **Files:** `ui/src/lib/canvas/compare/{compareStore.svelte.ts,Divider.svelte,labels.ts}`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/compare.test.ts`, `locales/vi.json`, `locales/en.json` (`view.compare.*`)
- **Mô tả:** Prepare sau 500 ms rảnh (không ở Tier C); peek khi giữ `\`; shader chọn texture theo divider; separator ARIA + phím; store theo `imageId` trong phiên.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-006, TC-UNIT-VIEW-007, TC-UNIT-VIEW-008, TC-UNIT-VIEW-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-08 — Overlay cảnh báo cháy/tối (`J`) + nút + API `toggleClipping`
- **Refs:** REQ-U04-15, AC-U04-11
- **Depends:** T-U04-05
- **Files:** `ui/src/lib/canvas/layers/clipping.glsl`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/clipping.test.ts`, `crates/literaw-core/tests/export_overlay_independent.rs`
- **Mô tả:** Shader theo `canvas-layers.md` §2 (sọc/chấm), áp cả khung Trước; kiểm export không đổi.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-010, TC-INT-VIEW-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-09 — Ghép overlay mask (red/bw/color_on_bw) thẳng hàng qua `geom_view_map`
- **Refs:** REQ-U04-16, REQ-U04-17, AC-U04-12
- **Depends:** T-U04-05, T-M01-13
- **Files:** `ui/src/lib/canvas/layers/mask.glsl`, `ui/src/lib/canvas/maskOverlay.ts`, `ui/tests/canvas/maskOverlay.test.ts`
- **Mô tả:** Lắng nghe trạng thái overlay của M01, tải URL theo `paramsVersion`, texture R8, ma trận O→V; cập nhật ≤ 1 khung hình sau khi tải. Nếu P10 chưa có `geom_view_map` → mở CHG đề xuất và dừng phần thẳng hàng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-011
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-10 — E2E pixel-exact (100 %, chia đôi), `\`, overlay mask, a11y
- **Refs:** AC-U04-02, AC-U04-06, AC-U04-07, AC-U04-12, AC-U04-16
- **Depends:** T-U04-07, T-U04-08, T-U04-09
- **Files:** `e2e/canvas/*.spec.ts`, `e2e/fixtures/canvas/**`
- **Mô tả:** Playwright + tauri-driver trên Windows: `readPixels` so khung; đo mép mask; axe; bàn phím; IME không kích hoạt phím.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-VIEW-001…004, TC-E2E-022, TC-E2E-011, TC-E2E-012, TC-E2E-013, TC-E2E-021
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U04-11 — Perf: pan/zoom FPS, `\` latency, present cost, VRAM khung Trước
- **Refs:** REQ-U04-05, REQ-U04-06, REQ-U04-08, REQ-U04-23, AC-U04-04, AC-U04-06, AC-U04-17
- **Depends:** T-U04-10
- **Files:** `tools/bench/canvas/**`, `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md`
- **Mô tả:** Kịch bản Tier A/B/C; PresentMon cho FPS; `dev_memory_stats` cho VRAM.
- **Routing:** model=sonnet · effort=medium · agent=test-writer (Opus nếu cần debug hiệu năng)
- **Test trước:** TC-PERF-VIEW-001…004, TC-PERF-PYR-002
- **DoD:**
  - [ ] Số đo vào verification §2 kèm máy/driver
- **Trạng thái:** Todo

## T-U04-12 — Review + verification + RTM + đề xuất cập nhật 05_API_CONTRACTS
- **Refs:** Q-U04-01…08
- **Depends:** T-U04-11
- **Files:** `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review; chuẩn bị CHG/ghi chú API cho `dev_compare_set` và `variant`.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
- **Trạng thái:** Todo
