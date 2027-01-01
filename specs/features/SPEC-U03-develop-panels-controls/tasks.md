---
id: TASKS-U03
spec: SPEC-U03
status: Active
---
# Tasks — SPEC-U03

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check` sạch; key i18n vi + en cùng PR (`pnpm i18n:check` xanh); mọi control mới có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị (trong spec): `01 → 02 → 03`; `04` (chỉ phụ thuộc F05); `{03, 04} → 05`; `03 → 06`; `{05, 06} → 07`; `05 → {08, 09, 10, 11}`; `{08, 09} → 12`; `10 → 13 → 14`; `{07, 11, 12, 14} → 15 → 16`. Phụ thuộc ngoài spec ghi ở `Depends` từng task.
IMP liên quan: IMP-UI-006, IMP-UI-007, IMP-UI-008, IMP-UI-009, IMP-UI-010, IMP-TIP-003.
Routing theo `01_SDD_METHODOLOGY.md` §7.2: UI component = Sonnet/medium; test từ AC = Haiku; perf/debug khó = Opus.

## T-U03-01 — Catalog store + fixture catalog sinh từ Rust + kiểm phủ manifest
- **Refs:** REQ-U03-01, REQ-U03-02, REQ-U03-03, AC-U03-01, `contracts/panel-manifest.develop.json`, IMP-TIP-003
- **Depends:** T-P02-06, T-U01-03, T-F04-04
- **Files:** `ui/src/lib/develop/catalog/{catalogStore.svelte.ts,coverage.ts,manifest.develop.json}`, `ui/tests/develop/coverage.test.ts`, `ui/tests/fixtures/param_catalog.raw.json`, `ui/tests/fixtures/param_catalog.rgb.json`, `ui/package.json` (script `fixtures:catalog`)
- **Mô tả:** Nạp `dev_param_catalog(sourceKind)` một lần/phiên (cache theo `apiVersion`); `checkCoverage` trả missing/extra/duplicate; fixture catalog lấy từ đầu ra `gen-contracts` (không viết tay). Chế độ cảnh báo/lỗi theo cờ `DEVUI_COVERAGE_STRICT` (mặc định cảnh báo — Q-U03-01); action có `paths` (vd. `rotate_flip`) được tính vào phủ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-001 (phủ: xóa 1 path → fail chỉ rõ path; thêm path lạ → extra), TC-UNIT-DEVUI-002 (minLevel = tier)
- **DoD:**
  - [x] DoD chung
  - [x] Fixture sinh bằng lệnh có trong `package.json` (`pnpm fixtures:catalog`)
- **Trạng thái:** Done (PR #309)

## T-U03-02 — `paramStore` theo path + `ParamCommitter` (throttleLatest, coalesceKey, rollback) + spike đo
- **Refs:** REQ-U03-04, REQ-U03-05, REQ-U03-31, REQ-U03-34, AC-U03-03, AC-U03-21, AC-U03-24
- **Depends:** T-U03-01, T-F04-05, T-F04-08
- **Files:** `ui/src/lib/develop/params/{paramStore.svelte.ts,commit.ts}`, `ui/tests/develop/commit.test.ts`, `ui/tests/develop/paramStore.test.ts`, `ui/bench/develop/commit.bench.ts`
- **Mô tả:** Store `$state` granular theo path; áp `dev://params-changed` (bỏ `source:'ui'` cũ); committer dùng `throttleLatest` (F04), `begin/push/end`, flush khi pointerup, rollback khi `E_INVALID_ARG` (1 toast/dragId); `reset('section')` = 1 `dev_set_params{patch:{<s>:null…}, label:'reset'}`, `reset('all')` = `dev_reset_params{scope:'all'}`. Spike ≤ 0,5 ngày: 120 slider giả trên WebView2 Tier C — ghi số đo vào verification §2.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-UI-002, TC-UNIT-DEVUI-004 (1 bước History/lần kéo), TC-UNIT-DEVUI-021 (120 control cập nhật 1 rAF, 0 patch ngược), TC-UNIT-DEVUI-023 (rollback)
- **DoD:**
  - [x] DoD chung
  - [x] Bench `commit.bench.ts`: input→IPC p95 ≤ 4 ms (mock)
- **Trạng thái:** Partial (PR #319) — code, test, bench xong; còn spike 120 slider trên WebView2 Tier C (cần máy Tier C)

## T-U03-03 — `ControlFactory` + thang (linear/mired/percent/angle) + parse/format số
- **Refs:** REQ-U03-01, REQ-U03-08, REQ-U03-09, REQ-U03-12, AC-U03-02, AC-U03-07, AC-U03-09, `contracts/control-mapping.md` §1–§2, §4, §7
- **Depends:** T-U03-02
- **Files:** `ui/src/lib/develop/controls/{ControlFactory.ts,scales.ts,numeric.ts}`, `ui/tests/develop/{factory,scales,numeric}.test.ts`
- **Mô tả:** Hàm thuần; mired theo bảng P05 (§2.5 plan P05); parse `,`/`.`/`−`, kẹp, định dạng `Intl` theo locale; `widget:'toggle'` cho enum 2 giá trị.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-003 (bảng kind→control), TC-UNIT-DEVUI-009 (duyệt toàn bộ lưới pos↔value; 80 % ≈ 12000 K), TC-UNIT-DEVUI-007 (parse vi/en, kẹp, invalid)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #321)

## T-U03-04 — Lint `literaw/no-param-literal`
- **Refs:** REQ-U03-01, AC-U03-01, Q-U03-09
- **Depends:** T-F05-10
- **Files:** `tools/eslint-plugin-literaw/src/rules/no-param-literal.ts`, `tools/eslint-plugin-literaw/src/index.mjs`, `tools/eslint-plugin-literaw/src/index.d.mts`, `tools/eslint-plugin-literaw/tests/no-param-literal.test.ts`, `ui/eslint.config.js`
- **Mô tả:** Báo lỗi khi `ui/src/lib/develop/**` truyền literal số vào prop `min|max|step|default` của control tham số; cho phép trong test/story.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-002 (case lint: `<Slider min={-5}>` lỗi; `<Slider {...desc}>` pass)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #164)

## T-U03-05 — `Slider.svelte` + `NumericField.svelte` + `Toggle`/`Segmented`/`Select` (CMP-01/02)
- **Refs:** REQ-U03-04, REQ-U03-06, REQ-U03-07, REQ-U03-08, REQ-U03-10, REQ-U03-11, REQ-U03-28, REQ-U03-29, REQ-U03-30, AC-U03-05, AC-U03-06, AC-U03-08, AC-U03-20, `contracts/control-mapping.md` §3
- **Depends:** T-U03-03, T-U03-04, T-F05-12, T-U01-04
- **Files:** `ui/src/lib/develop/controls/{Slider,NumericField,Toggle,Segmented,Select}.svelte`, `ui/tests/develop/slider.test.ts`, `ui/tests/develop/numericField.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.control.*`, `edit.control.numeric_entry`)
- **Mô tả:** Ma trận tương tác §3, ARIA slider, chấm "đã chỉnh" có hình dạng, vạch neutral, gradient track (temp/tint/hue), nhấp đúp/Delete đặt lại, cuộn có điều kiện, ẩn tooltip khi kéo (`suppress drag` của F05), `HelpTip` với `slider{defaultValue, format}`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-001, TC-UNIT-DEVUI-005, TC-UNIT-DEVUI-006, TC-UNIT-DEVUI-008, TC-UNIT-DEVUI-020
- **DoD:**
  - [ ] DoD chung
  - [ ] axe (Vitest browser) 0 lỗi cho 3 trạng thái (default, modified, disabled)
- **Trạng thái:** Done (PR #337)

## T-U03-06 — Histogram: decode Channel, vẽ, chỉ báo cháy, readout pixel
- **Refs:** REQ-U03-14, REQ-U03-15, REQ-U03-17, AC-U03-11, AC-U03-12, IMP-UI-010
- **Depends:** T-U03-03, T-F04-07, T-U01-04, T-U04-08
- **Files:** `ui/src/lib/develop/histogram/{Histogram.svelte,decode.ts,regions.ts}`, `ui/tests/develop/histogram.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.histogram.*`)
- **Mô tả:** Mở Channel `dev_get_histogram` theo session (mock IPC tới khi core có lệnh — spec §8); `decodeHistogram` dùng `parseHeader` của `ui/src/lib/ipc/frames.ts` (F04 binary-frames kind=1); chỉ báo cháy theo REQ-U03-15 (DEC-099); canvas 2D; chỉ báo cháy gọi `view.toggleClipping()` (U04) và phím `J` qua ShortcutRegistry; readout `dev_get_pixel_info` ≤ 20 Hz.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HIST-001 (decode khung hỏng → null), TC-UNIT-DEVUI-011 (≤ 50 ms sau khung final, ≤ 10 Hz khi kéo, aria)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #334)

## T-U03-07 — Kéo trực tiếp 5 vùng histogram
- **Refs:** REQ-U03-16, AC-U03-12
- **Depends:** T-U03-06, T-U03-05
- **Files:** `ui/src/lib/develop/histogram/{Histogram.svelte,regions.ts}`, `ui/tests/develop/histogramDrag.test.ts`
- **Mô tả:** Hover tô vùng + tooltip tên tham số; kéo ngang → `ParamCommitter` với path vùng; tỉ lệ px→step như slider tương ứng.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-012
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #351)

## T-U03-08 — Curve editor (CMP-04): hình học, chuột, bàn phím, `curve_sample`
- **Refs:** REQ-U03-18, REQ-U03-19, REQ-U03-20, AC-U03-13, AC-U03-14, IMP-UI-007
- **Depends:** T-U03-05, T-P06-10
- **Files:** `ui/src/lib/develop/controls/CurveEditor.svelte`, `ui/src/lib/develop/controls/curve/{geometry.ts,keyboard.ts}`, `ui/tests/develop/curve.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.curve.channel_*`, `edit.curve.add_point`, `edit.curve.max_points`, `edit.curve.point_valuetext`)
- **Mô tả:** Không gian [0,1]², tối đa 16 điểm, khóa đơn điệu (`edit.curve.monotone_lock` của P06), kênh RGB/R/G/B, histogram nền, đường vẽ từ `curve_sample` (throttle rAF), parametric slider + tay nắm chia vùng, Fade.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-CRV-001 (16 điểm, xóa, đầu mút), TC-UNIT-DEVUI-013 (khóa đơn điệu, sai lệch vẽ ≤ 0,5 px), TC-UNIT-DEVUI-014 (bàn phím, valuetext vi/en)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #350)

## T-U03-09 — Bánh xe màu (CMP-05) + Blending/Balance
- **Refs:** REQ-U03-21, REQ-U03-22, AC-U03-15, IMP-UI-008
- **Depends:** T-U03-05
- **Files:** `ui/src/lib/develop/controls/ColorWheel.svelte`, `ui/src/lib/develop/controls/wheel/{polar.ts,keyboard.ts}`, `ui/tests/develop/wheel.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.grading.wheel_reset`, `edit.grading.axis.*`)
- **Mô tả:** Bitmap hue cache, chấm kéo → patch `{h,s}`, Shift khóa hue, Luminance slider, ô số, nhấp đúp tâm reset; ARIA group + 3 slider.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-015
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #344)

## T-U03-10 — Panel Hồ sơ/LUT + Cơ bản (WB, Tone, Presence, Tự động, preset WB, nhập LUT) + Màu (Vibrance/Saturation)
- **Refs:** REQ-U03-12, REQ-U03-13, REQ-U03-25, REQ-U03-26, AC-U03-10, AC-U03-17, IMP-UI-006
- **Depends:** T-U03-05, T-P05-21, T-P05-22, T-P08-12, T-U01-08
- **Files:** `ui/src/lib/develop/panels/{ProfilePanel,BasicPanel,ColorPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/basicPanel.test.ts`, `ui/tests/develop/profilePanel.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.panel.reset`, `edit.panel.reset_all`)
- **Mô tả:** Dựng từ manifest; "Đặt lại" nhóm và "Đặt lại tất cả" (dialog `common.dialog.confirm_reset`, gắn hành động menu `common.menu.edit.reset_all`); Tự động (`Ctrl+U`) → `dev_auto_tone(include_wb=false)` + 1 patch `label:'auto'`; preset WB theo P05 (`dev_wb_info`); kéo-thả `.cube`/Hald → `look_import_lut`/`look_import_lut_bytes` (P08), `E_INVALID_ARG` `params.path = lut|hald` → `common.error.lut_invalid`/`hald_invalid`; panel `edit.color` (Vibrance/Saturation) dựng từ manifest.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-010, TC-UNIT-DEVUI-017
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #571)

## T-U03-11 — Panel HSL, Chi tiết, Quang học (dựng từ manifest)
- **Refs:** REQ-U03-02, REQ-U03-28, AC-U03-19
- **Depends:** T-U03-05
- **Files:** `ui/src/lib/develop/panels/{HslPanel,DetailPanel,OpticsPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/panels.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.detail.view_100`)
- **Mô tả:** HSL theo tab H/S/L hoặc theo dải (UX chọn ở T-U03-16; mặc định tab H/S/L); Chi tiết có nút "Xem 100 %" gọi `view.zoomTo('actual')` (U04); Quang học hiển thị lens khớp + `disabledReasonKey` khi không có profile; AI denoise (`/denoise/mode`, `widget:'toggle'`, Q-P09-07) khóa kèm lý do khi thiếu model, `/denoise/ai_strength` chỉ hiện khi bật; `/demosaic/method` dạng Select (P03 §6). Không hiện thực `Alt` xem mặt nạ Masking (Q-U03-07).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-019 (help key + disabled reason)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #349)

## T-U03-12 — Panel Đường cong + Color grading (gắn curve editor & wheel)
- **Refs:** REQ-U03-18, REQ-U03-21, AC-U03-13, AC-U03-15
- **Depends:** T-U03-08, T-U03-09
- **Files:** `ui/src/lib/develop/panels/{CurvePanel,GradingPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/curvePanel.test.ts`
- **Mô tả:** Đăng ký `edit.curve`, `edit.grading` (minLevel `advanced`), nút đặt lại section.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-013 (tích hợp panel)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #354)

## T-U03-13 — Công cụ trên ảnh: eyedropper WB + TAT HSL
- **Refs:** REQ-U03-23, REQ-U03-24, AC-U03-16
- **Depends:** T-U03-10, T-U04-05, T-P05-21, T-P07-10, T-P07-11, T-U01-04
- **Files:** `ui/src/lib/develop/tools/{WbPicker.ts,HslTat.ts}`, `ui/tests/develop/tools.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.wb.picker`, `edit.wb.picker_out_of_range`, `edit.hsl.tat` nếu P05/P07 chưa thêm)
- **Mô tả:** Cài `CanvasTool` vào `CanvasToolHost` (U04); eyedropper `W` → `dev_wb_pick(radius=2)` theo REQ-U03-23 (`clamped` → áp + toast; `E_INVALID_ARG{path:'wb_pick'}` → toast, không patch); Esc thoát; TAT dùng `dev_color_sample` + `hsl_tat_patch` + committer `coalesceKey "tat"`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-016
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #580)

## T-U03-14 — Công cụ Crop/Straighten + panel Crop
- **Refs:** REQ-U03-27, AC-U03-18, IMP-UI-009
- **Depends:** T-U03-13, T-P10-03, T-P10-09, T-U04-13, T-P10-19
- **Files:** `ui/src/lib/develop/tools/CropTool.ts`, `ui/src/lib/develop/panels/CropPanel.svelte`, `ui/tests/develop/crop.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.crop.tool`, `edit.crop.grid_overlay`)
- **Mô tả:** Phím `Shift+C` (Q-U03-03); khung + 8 tay nắm + lưới 1/3, khóa tỉ lệ, `fit_crop`/`geom_rotate` của P10 (xoay 90°/lật qua `geom_rotate`, REQ-P10-09), straighten từ đoạn kéo (±0,1°), patch khi thả; tương đương bàn phím bằng ô số trong panel; yêu cầu U04 hiện khung chưa crop (`wantsUncropped`).
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-018
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #655)

## T-U03-15 — Banner cảnh báo Develop + E2E + perf
- **Refs:** REQ-U03-05, REQ-U03-32, REQ-U03-33, AC-U03-04, AC-U03-19, AC-U03-22, AC-U03-23
- **Depends:** T-U03-07, T-U03-11, T-U03-12, T-U03-14
- **Files:** `ui/src/lib/develop/WarningBanner.svelte`, `ui/tests/develop/banner.test.ts`, `e2e/develop/*.spec.ts`, `tools/bench/slider_latency/**`
- **Mô tả:** Banner CMP-11 (1 cùng lúc, Tại sao?/Bỏ qua); E2E Windows: reset, histogram kéo, curve + NVDA, eyedropper/TAT, LUT, crop, ma trận layout; perf input→present Tier A/B/C, mount, 120 control.
- **Routing:** model=haiku · effort=medium · agent=test-writer (perf harness: sonnet)
- **Test trước:** TC-UNIT-DEVUI-022, TC-E2E-DEVUI-001…007, TC-PERF-DEVUI-001…004, TC-E2E-003, TC-E2E-014, TC-E2E-021
- **DoD:**
  - [ ] DoD chung
  - [ ] Số đo ghi verification §2 kèm máy/driver
- **Trạng thái:** Partial — Chromium qua IPC giả lập. Còn ngân sách input→IPC, histogram và kiểm chứng Windows/NVDA, Tier A/B/C

## T-U03-16 — Review UX/a11y + verification + RTM
- **Refs:** REQ-U03-29, AC-U03-19, Q-U03-01…09
- **Depends:** T-U03-15
- **Files:** `specs/features/SPEC-U03-develop-panels-controls/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review theo spec + constitution; UX xác nhận vùng histogram, tab HSL, phím mới (`W`, `Shift+C`), hành vi cuộn (Q-U03-04, phản hồi beta); bật `DEVUI_COVERAGE_STRICT=1` khi P05–P10 Done i18n; mọi thay đổi hành vi so với spec Approved ⇒ CHG.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** `cargo run -p speclint` + `pnpm i18n:check` + test phủ ở chế độ strict xanh (review, không thêm mã)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
  - [ ] Ký UX Lead
- **Trạng thái:** Partial — đã rà soát và cập nhật RTM; strict catalog chưa đạt, còn bằng chứng Windows/beta và chữ ký UX Lead
