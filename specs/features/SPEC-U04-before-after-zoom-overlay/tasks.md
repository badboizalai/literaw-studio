---
id: TASKS-U04
spec: SPEC-U04
status: Active
---
# Tasks — SPEC-U04

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`, `cargo nextest` nếu có Rust); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check`, `cargo fmt`, `clippy -D warnings` sạch; key i18n vi + en cùng PR; mọi control mới có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 05}`; `03 → 04 → 06 → 07`; `{05, 06} → 09`; `05 → 08`; `{07, 08, 09} → 10 → 11 → 12`. Ngoài spec: T-F02-07 → 01; T-U01-04 → {04, 08}; T-U01-10 → 04; {T-P11-15, T-P02-11, T-P10-08} → 06; T-M01-13 → 09 (CHG-0033).
IMP liên quan: IMP-UI-003, IMP-UI-010.

## T-U04-01 — Spike: upload texture + present trên WebView2 theo mode sink F02
- **Refs:** REQ-U04-23, AC-U04-17, NFR-004
- **Depends:** T-F02-07
- **Files:** `spikes/u04-present/**` (trên `main`, CHG-014), `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Đo nhận khung → present (2560×1440 RGBA8, khung tổng hợp) với Mode B SharedBuffer và C3 `Channel` thô (ADR-012/DEC-175) trên Tier B/C; so `texSubImage2D` vs `createImageBitmap`. Quyết định đường upload.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** n/a (spike) — script đo xuất JSON
- **DoD:**
  - [ ] Số đo vào verification §2
  - [ ] Không merge vào `main`
- **Trạng thái:** In Progress (harness `spikes/u04-present` xong; chờ số đo thật trên máy Tier B/C, BLK-007)

## T-U04-02 — `transform.ts` + `zoom.ts` thuần (zoom quanh điểm, preset, bậc, kẹp pan, round-trip)
- **Refs:** REQ-U04-02, REQ-U04-03, REQ-U04-04, REQ-U04-07, AC-U04-02, AC-U04-03, AC-U04-05
- **Depends:** T-U04-01
- **Files:** `ui/src/lib/canvas/{transform.ts,zoom.ts}`, `ui/tests/canvas/transform.test.ts`, `ui/tests/canvas/zoom.test.ts`
- **Mô tả:** Hàm thuần theo `contracts/view_types.ts` và `canvas-layers.md` §4; 100 % theo DPR.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-002 (100 % = 1 px thiết bị), TC-UNIT-VIEW-003 (Z giữ điểm), TC-UNIT-VIEW-005 (kẹp pan)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #214)

## T-U04-03 — `ImageCanvas.svelte` WebGL2: nhận khung, lọc gen/session, vẽ theo transform, mất context
- **Refs:** REQ-U04-01, REQ-U04-03, REQ-U04-20, REQ-U04-21, REQ-U04-23, AC-U04-01, AC-U04-15, AC-U04-16, AC-U04-17
- **Depends:** T-U04-02
- **Files:** `ui/src/lib/canvas/{ImageCanvas.svelte,frames.ts}`, `ui/src/lib/canvas/layers/image.glsl`, `ui/tests/canvas/frames.test.ts`, `ui/tests/canvas/imageCanvas.test.ts`, `locales/vi.json`, `locales/en.json` (`view.canvas.aria`, `view.canvas.loading`)
- **Mô tả:** Dùng parser `ui/src/lib/ipc/frames.ts` (F04) khi khung qua Channel; texture + `roi` (vắng = toàn ảnh) + `level`; NEAREST ≥ 100 %; giữ khung cuối khi `dev://degraded`/không có khung > 1 s; `webglcontextrestored`; `aria-label` động.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-001, TC-UNIT-VIEW-014, TC-UNIT-VIEW-015
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #229)

## T-U04-04 — `viewportSync`: `dev_set_viewport` ≤ 1/khung + settle 120 ms; pan chuột/phím/cuộn; điều khiển zoom + thanh trạng thái
- **Refs:** REQ-U04-03, REQ-U04-04, REQ-U04-05, REQ-U04-06, REQ-U04-07, REQ-U04-22, AC-U04-03, AC-U04-04
- **Depends:** T-U04-03, T-U01-04, T-U01-10
- **Files:** `ui/src/lib/canvas/viewportSync.ts`, `ui/src/lib/canvas/ZoomControls.svelte`, `ui/tests/canvas/viewportSync.test.ts`, `locales/vi.json`, `locales/en.json` (`view.zoom.menu`, `view.zoom.{fill,actual,double,in,out}` — nội dung theo P11 §6)
- **Mô tả:** Dùng lại hành động U01 `view.zoom_toggle` (`KeyZ`); đăng ký mới `view.zoom_fit` `Ctrl+Digit0`, `view.zoom_actual` `Ctrl+Digit1`, `view.zoom_in` `Ctrl+Equal`, `view.zoom_out` `Ctrl+Minus` (phạm vi `edit`/`retouch`/`effects`) qua ShortcutRegistry U01; `Space`/mũi tên là phím cục bộ canvas; báo `zoomPercent` cho `view.status.zoom` (U01); menu zoom dùng `view.zoom.*` (P11).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-004 (≤ 1 lời gọi/khung, settled sau 120 ms)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #265)

## T-U04-05 — `CanvasToolHost` + lớp công cụ + `Space` tạm pan + `wantsUncropped`
- **Refs:** REQ-U04-17, REQ-U04-18, REQ-U04-19, AC-U04-13, AC-U04-14
- **Depends:** T-U04-02
- **Files:** `ui/src/lib/canvas/tools/CanvasToolHost.ts`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/toolHost.test.ts`
- **Mô tả:** Một công cụ hoạt động; chuyển con trỏ → `CanvasPointer` (khung V chuẩn hóa); canvas 2D cho tay nắm; khung P cho Crop (vùng ngoài crop tối 60 %).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-012 (50 điểm từ PRNG có seed ≤ 0,5 px ảnh; không thêm `fast-check`), TC-UNIT-VIEW-013
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #241)

## T-U04-06 — Core: `dev_compare_set` (off/prepare/show, base) + generation Before + `geom_view_map` + `variant`/`roi` trong `dev://preview-frame`
- **Refs:** REQ-U04-12, REQ-U04-13, AC-U04-09, `contracts/ipc-view.md`
- **Depends:** T-U04-04, T-P11-15, T-P02-11, T-P10-08
- **Files:** `crates/literaw-core/src/compare/mod.rs`, `crates/literaw-core/src/lib.rs` (khai báo), `crates/literaw-core/tests/compare.rs`, `crates/literaw-app/src/ipc/compare.rs`, `crates/literaw-app/src/ipc/mod.rs` (khai báo), `crates/literaw-app/src/ipc/events.rs`, `specs/changes/CHG-nnnn-f04-preview-frame-variant-roi.md`, `specs/features/SPEC-F04-typed-ipc/contracts/events.md` (chỉ sau khi CHG được duyệt)
- **Mô tả:** `params_before(base)` (`DevelopParams::defaults_for` ⊕ geometry; hoặc reset retouch/heal); render ưu tiên thấp khi `prepare`; khóa cache theo `ipc-view.md` §3 (`params_hash`); `geom_view_map` (O→V 3×3 + crop từ `literaw_core::geom`). Chữ ký đã chốt (DEC-100, CHG-0033). `variant`/`roi?` sửa hợp đồng F04 Approved ⇒ bước đầu tạo CHG cộng thêm F04, dừng chờ duyệt rồi mới sửa `events.md`/`events.rs`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-VIEW-001 (params_before đúng cho 2 base; cache `original` không vô hiệu khi đổi tone, cache `pre_retouch` có vô hiệu), TC-INT-VIEW-003 (`geom_view_map` khớp `geom_map_source_to_view` P10 ≤ 0,5 px ở crop + xoay + phối cảnh), TC-GOLD-VIEW-001
- **DoD:**
  - [ ] DoD chung
  - [x] `cargo run -p gen-contracts` cập nhật bindings, diff sạch
- **Trạng thái:** Done (PR #333; CHG-0044, CHG-0046). Còn nợ: TC-GOLD-VIEW-001 mới chạy trên chuỗi CPU một phần, chờ N17 và renderer thật (verification.md §6)

## T-U04-07 — UI so sánh: giữ `\`, chia đôi `Y`/`Shift+Y`, thanh chia, cạnh nhau (cờ), nhãn, `base`, nhớ theo ảnh
- **Refs:** REQ-U04-08, REQ-U04-09, REQ-U04-10, REQ-U04-11, REQ-U04-14, REQ-U04-22, AC-U04-06, AC-U04-07, AC-U04-08, AC-U04-10
- **Depends:** T-U04-06
- **Files:** `ui/src/lib/canvas/compare/{compareStore.svelte.ts,Divider.svelte,labels.ts}`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/compare.test.ts`, `locales/vi.json`, `locales/en.json` (`view.compare.*`)
- **Mô tả:** Prepare sau 500 ms rảnh (không ở Tier C); peek khi giữ `\` qua hành động U01 `view.before_after` (tool-leaf `view.compare.before_after`); đăng ký mới `view.compare_split` `KeyY`, `view.compare_orientation` `Shift+KeyY` (phạm vi `edit`/`retouch`/`effects`); shader chọn texture theo divider; separator ARIA + phím; store theo `imageId` trong phiên.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-006, TC-UNIT-VIEW-007, TC-UNIT-VIEW-008, TC-UNIT-VIEW-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #355)

## T-U04-08 — Overlay cảnh báo cháy/tối (`J`) + nút + API `toggleClipping`
- **Refs:** REQ-U04-15, AC-U04-11
- **Depends:** T-U04-05, T-U01-04
- **Files:** `ui/src/lib/canvas/layers/clipping.glsl`, `ui/src/lib/canvas/ImageCanvas.svelte`, `ui/tests/canvas/clipping.test.ts`, `crates/literaw-core/tests/export_overlay_independent.rs`
- **Mô tả:** Shader theo `canvas-layers.md` §2 (sọc/chấm, ngưỡng DEC-099), áp cả khung Trước; `J` qua hành động U01 `view.clipping` (phạm vi `edit`); kiểm export không đổi.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-010, TC-INT-VIEW-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** In Progress (lớp cháy/tối + `toggleClipping` xong, TC-UNIT-VIEW-010 đạt; còn TC-INT-VIEW-002 và nút/`J` nối vào shell)

## T-U04-09 — Ghép overlay mask (red/bw/color_on_bw) thẳng hàng qua `geom_view_map`
- **Refs:** REQ-U04-16, REQ-U04-17, AC-U04-12
- **Depends:** T-U04-05, T-U04-06, T-M01-13
- **Files:** `ui/src/lib/canvas/layers/mask.glsl`, `ui/src/lib/canvas/maskOverlay.ts`, `ui/tests/canvas/maskOverlay.test.ts`
- **Mô tả:** Lắng nghe trạng thái overlay của M01, tải URL theo `paramsVersion`, texture R8, ma trận O→V từ `geom_view_map` (T-U04-06); cập nhật ≤ 1 khung hình sau khi tải.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-VIEW-011
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #594)

## T-U04-10 — E2E pixel-exact (100 %, chia đôi), `\`, overlay mask, a11y
- **Refs:** AC-U04-02, AC-U04-06, AC-U04-07, AC-U04-12, AC-U04-16
- **Depends:** T-U04-07, T-U04-08, T-U04-09
- **Files:** `ui/e2e/canvas/*.spec.ts`, `ui/e2e/fixtures/canvas/**`
- **Mô tả:** Playwright + tauri-driver trên Windows: `readPixels` so khung; đo mép mask; axe; bàn phím; IME không kích hoạt phím.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-VIEW-001…004, TC-E2E-022, TC-E2E-011, TC-E2E-012, TC-E2E-013, TC-E2E-021
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** In Progress (PR #669) — Playwright Chromium đạt 8/8; còn kịch bản Windows/WebView2 với tauri-driver và core thật

## T-U04-11 — Perf: pan/zoom FPS, `\` latency, present cost, VRAM khung Trước
- **Refs:** REQ-U04-05, REQ-U04-06, REQ-U04-08, REQ-U04-23, AC-U04-04, AC-U04-06, AC-U04-17
- **Depends:** T-U04-10
- **Files:** `tools/bench/canvas/**`, `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md`
- **Mô tả:** Kịch bản Tier A/B/C; PresentMon cho FPS; `dev_memory_stats` cho VRAM.
- **Routing:** model=sonnet · effort=medium · agent=test-writer (Opus nếu cần debug hiệu năng)
- **Test trước:** TC-PERF-VIEW-001…004, TC-PERF-PYR-002
- **DoD:**
  - [ ] Số đo vào verification §2 kèm máy/driver
- **Trạng thái:** In Progress — có harness và số đo Tier A (verification §2); chờ Tier B/C, PresentMon và đường tile L0 trong app

## T-U04-12 — Review + verification + RTM + đề xuất cập nhật 05_API_CONTRACTS
- **Refs:** Q-U04-01…08 (đã chốt ở CHG-0033)
- **Depends:** T-U04-11
- **Files:** `specs/features/SPEC-U04-before-after-zoom-overlay/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review; ghi chú cho đợt sync tài liệu: 05_API_CONTRACTS §5 (`dev_compare_set`, `geom_view_map`, `variant`/`roi`), FR-028 (giữ `\`), token `--mask-overlay` 50 %.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [x] Ma trận AC đủ bằng chứng
- **Trạng thái:** Done (PR #770)

## T-U04-13 — Mở ảnh từ Thư viện và gắn `ImageCanvas` vào module Chỉnh sửa
- **Refs:** CHG-0085, REQ-U04-01, REQ-U04-06, REQ-U04-20
- **Depends:** T-P11-20
- **Files:** `ui/src/lib/shell/AppShell.svelte`, `ui/src/lib/develop/canvas/**`, `ui/src/lib/canvas/{frames.ts,viewportSync.ts}`, `ui/src/routes/library/**`, `ui/tests/develop/openImage.test.ts`, `ui/e2e/develop/open-edit.spec.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Enter hoặc nhấp đúp trong Thư viện mở ảnh qua `dev_open_image` và chuyển sang Chỉnh sửa. Gắn `ImageCanvas` (tải động) với nguồn khung thật, crossfade từ JPEG nhúng, `dev_set_viewport`, đổi ảnh từ filmstrip, đóng phiên cũ. Có trạng thái trống, đang tải và lỗi. Nối công cụ hút WB và TAT vào `CanvasToolHost`.
- **Routing:** model=opus · effort=high · agent=implementer-ui
- **Test trước:** E2E: mở ảnh, thấy khung `final`, kéo Phơi sáng, thấy khung có `paramsVersion` mới; đổi ảnh nhanh không hiện khung của ảnh cũ; lỗi decode hiện thông báo
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings (Rust) hoặc lint, check (UI)
  - [x] verification.md ghi kết quả và phần còn thiếu
- **Trạng thái:** Done (PR #634)
