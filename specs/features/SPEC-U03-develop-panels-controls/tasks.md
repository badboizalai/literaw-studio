---
id: TASKS-U03
spec: SPEC-U03
status: Draft
---
# Tasks — SPEC-U03

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check` sạch; key i18n vi + en cùng PR (`pnpm i18n:check` xanh); mọi control mới có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 04}`; `03 → {05, 06, 07}`; `04 → 05`; `05 → {08, 09, 10, 11}`; `{06, 07} → 12`; `05 → 13 → 14`; tất cả → 15 → 16.
IMP liên quan: IMP-UI-006, IMP-UI-007, IMP-UI-008, IMP-UI-009, IMP-UI-010, IMP-TIP-003.
Routing theo `01_SDD_METHODOLOGY.md` §7.2: UI component = Sonnet/medium; test từ AC = Haiku; perf/debug khó = Opus.

## T-U03-01 — Catalog store + fixture catalog sinh từ Rust + kiểm phủ manifest
- **Refs:** REQ-U03-01, REQ-U03-02, REQ-U03-03, AC-U03-01, `contracts/panel-manifest.develop.json`, IMP-TIP-003
- **Depends:** T-P02-06, T-U01-03
- **Files:** `ui/src/lib/develop/catalog/{catalogStore.svelte.ts,coverage.ts,manifest.develop.json}`, `ui/tests/develop/coverage.test.ts`, `ui/tests/fixtures/param_catalog.raw.json`, `ui/tests/fixtures/param_catalog.rgb.json`
- **Mô tả:** Nạp `dev_param_catalog(sourceKind)` một lần/phiên (cache theo `apiVersion`); `checkCoverage` trả missing/extra/duplicate; fixture catalog lấy từ đầu ra `gen-contracts` (không viết tay). Chế độ cảnh báo/lỗi theo cờ `DEVUI_COVERAGE_STRICT` (Q-U03-01).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-001 (phủ: xóa 1 path → fail chỉ rõ path; thêm path lạ → extra), TC-UNIT-DEVUI-002 (minLevel = tier)
- **DoD:**
  - [ ] DoD chung
  - [ ] Fixture sinh bằng lệnh có trong `package.json` (`pnpm fixtures:catalog`)
- **Trạng thái:** Todo

## T-U03-02 — `paramStore` theo path + `ParamCommitter` (throttleLatest, coalesceKey, rollback) + spike đo
- **Refs:** REQ-U03-04, REQ-U03-05, REQ-U03-31, REQ-U03-34, AC-U03-03, AC-U03-21, AC-U03-24
- **Depends:** T-U03-01
- **Files:** `ui/src/lib/develop/params/{paramStore.svelte.ts,commit.ts}`, `ui/tests/develop/commit.test.ts`, `ui/tests/develop/paramStore.test.ts`, `ui/bench/develop/commit.bench.ts`
- **Mô tả:** Store `$state` granular theo path; áp `dev://params-changed` (bỏ `source:'ui'` cũ); committer dùng `throttleLatest` (F04), `begin/push/end`, flush khi pointerup, rollback khi `E_INVALID_ARG` (1 toast/dragId). Spike ≤ 0,5 ngày: 120 slider giả trên WebView2 Tier C — ghi số đo vào verification §2.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-UI-002, TC-UNIT-DEVUI-004 (1 bước History/lần kéo), TC-UNIT-DEVUI-021 (120 control cập nhật 1 rAF, 0 patch ngược), TC-UNIT-DEVUI-023 (rollback)
- **DoD:**
  - [ ] DoD chung
  - [ ] Bench `commit.bench.ts`: input→IPC p95 ≤ 4 ms (mock)
- **Trạng thái:** Todo

## T-U03-03 — `ControlFactory` + thang (linear/mired/percent/angle) + parse/format số
- **Refs:** REQ-U03-01, REQ-U03-08, REQ-U03-09, REQ-U03-12, AC-U03-02, AC-U03-07, AC-U03-09, `contracts/control-mapping.md` §1–§2, §4, §7
- **Depends:** T-U03-02
- **Files:** `ui/src/lib/develop/controls/{ControlFactory.ts,scales.ts,numeric.ts}`, `ui/tests/develop/{factory,scales,numeric}.test.ts`
- **Mô tả:** Hàm thuần; mired theo bảng P05 (§2.5 plan P05); parse `,`/`.`/`−`, kẹp, định dạng `Intl` theo locale.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-003 (bảng kind→control), TC-UNIT-DEVUI-009 (fast-check pos↔value; 80 % ≈ 12000 K), TC-UNIT-DEVUI-007 (parse vi/en, kẹp, invalid)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-04 — Lint `literaw/no-param-literal`
- **Refs:** REQ-U03-01, AC-U03-01, Q-U03-09
- **Depends:** T-F05-10
- **Files:** `tools/eslint-plugin-literaw/rules/no-param-literal.ts`, `tools/eslint-plugin-literaw/tests/no-param-literal.test.ts`, `ui/eslint.config.js`
- **Mô tả:** Báo lỗi khi `ui/src/lib/develop/**` truyền literal số vào prop `min|max|step|default` của control tham số; cho phép trong test/story.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-002 (case lint: `<Slider min={-5}>` lỗi; `<Slider {...desc}>` pass)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-05 — `Slider.svelte` + `NumericField.svelte` + `Toggle`/`Segmented`/`Select` (CMP-01/02)
- **Refs:** REQ-U03-04, REQ-U03-06, REQ-U03-07, REQ-U03-08, REQ-U03-10, REQ-U03-11, REQ-U03-28, REQ-U03-29, REQ-U03-30, AC-U03-05, AC-U03-06, AC-U03-08, AC-U03-20, `contracts/control-mapping.md` §3
- **Depends:** T-U03-03, T-U03-04, T-F05-12
- **Files:** `ui/src/lib/develop/controls/{Slider,NumericField,Toggle,Segmented,Select}.svelte`, `ui/tests/develop/slider.test.ts`, `ui/tests/develop/numericField.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.control.*`, `edit.control.numeric_entry`)
- **Mô tả:** Ma trận tương tác §3, ARIA slider, chấm "đã chỉnh" có hình dạng, vạch neutral, gradient track (temp/tint/hue), nhấp đúp/Delete đặt lại, cuộn có điều kiện, ẩn tooltip khi kéo (`suppress drag` của F05), `HelpTip` với `slider{defaultValue, format}`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-001, TC-UNIT-DEVUI-005, TC-UNIT-DEVUI-006, TC-UNIT-DEVUI-008, TC-UNIT-DEVUI-020
- **DoD:**
  - [ ] DoD chung
  - [ ] axe (Vitest browser) 0 lỗi cho 3 trạng thái (default, modified, disabled)
- **Trạng thái:** Todo

## T-U03-06 — Histogram: decode Channel, vẽ, chỉ báo cháy, readout pixel
- **Refs:** REQ-U03-14, REQ-U03-15, REQ-U03-17, AC-U03-11, AC-U03-12, IMP-UI-010
- **Depends:** T-U03-03
- **Files:** `ui/src/lib/develop/histogram/{Histogram.svelte,decode.ts,regions.ts}`, `ui/tests/develop/histogram.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.histogram.*`)
- **Mô tả:** Mở Channel `dev_get_histogram` theo session; `decodeHistogram` theo F04 binary-frames kind=1; canvas 2D; chỉ báo cháy gọi `view.toggleClipping()` (U04) và phím `J` qua ShortcutRegistry; readout `dev_get_pixel_info` ≤ 20 Hz.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HIST-001 (decode khung hỏng → null), TC-UNIT-DEVUI-011 (≤ 50 ms sau khung final, ≤ 10 Hz khi kéo, aria)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-07 — Kéo trực tiếp 5 vùng histogram
- **Refs:** REQ-U03-16, AC-U03-12
- **Depends:** T-U03-06, T-U03-05
- **Files:** `ui/src/lib/develop/histogram/{Histogram.svelte,regions.ts}`, `ui/tests/develop/histogramDrag.test.ts`
- **Mô tả:** Hover tô vùng + tooltip tên tham số; kéo ngang → `ParamCommitter` với path vùng; tỉ lệ px→step như slider tương ứng.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-012
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-08 — Curve editor (CMP-04): hình học, chuột, bàn phím, `curve_sample`
- **Refs:** REQ-U03-18, REQ-U03-19, REQ-U03-20, AC-U03-13, AC-U03-14, IMP-UI-007
- **Depends:** T-U03-05, T-P06-10
- **Files:** `ui/src/lib/develop/controls/CurveEditor.svelte`, `ui/src/lib/develop/controls/curve/{geometry.ts,keyboard.ts}`, `ui/tests/develop/curve.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.curve.channel_*`, `edit.curve.add_point`, `edit.curve.max_points`, `edit.curve.point_valuetext`)
- **Mô tả:** Không gian [0,1]², tối đa 16 điểm, khóa đơn điệu (`edit.curve.monotone_lock` của P06), kênh RGB/R/G/B, histogram nền, đường vẽ từ `curve_sample` (throttle rAF), parametric slider + tay nắm chia vùng, Fade.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-CRV-001 (16 điểm, xóa, đầu mút), TC-UNIT-DEVUI-013 (khóa đơn điệu, sai lệch vẽ ≤ 0,5 px), TC-UNIT-DEVUI-014 (bàn phím, valuetext vi/en)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-09 — Bánh xe màu (CMP-05) + Blending/Balance
- **Refs:** REQ-U03-21, REQ-U03-22, AC-U03-15, IMP-UI-008
- **Depends:** T-U03-05
- **Files:** `ui/src/lib/develop/controls/ColorWheel.svelte`, `ui/src/lib/develop/controls/wheel/{polar.ts,keyboard.ts}`, `ui/tests/develop/wheel.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.grading.wheel_reset`, `edit.grading.axis.*`)
- **Mô tả:** Bitmap hue cache, chấm kéo → patch `{h,s}`, Shift khóa hue, Luminance slider, ô số, nhấp đúp tâm reset; ARIA group + 3 slider.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-015
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-10 — Panel Hồ sơ/LUT + Cơ bản (WB, Tone, Presence, Tự động, preset WB, nhập LUT)
- **Refs:** REQ-U03-12, REQ-U03-13, REQ-U03-25, REQ-U03-26, AC-U03-10, AC-U03-17, IMP-UI-006
- **Depends:** T-U03-05
- **Files:** `ui/src/lib/develop/panels/{ProfilePanel,BasicPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/basicPanel.test.ts`, `ui/tests/develop/profilePanel.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.panel.reset`, `edit.panel.reset_all`)
- **Mô tả:** Dựng từ manifest; "Đặt lại" nhóm và "Đặt lại tất cả" (dialog `common.dialog.confirm_reset`, gắn hành động menu `common.menu.edit.reset_all`); Tự động → `dev_auto_tone` + 1 patch `label:'auto'`; preset WB theo P05; kéo-thả `.cube`/Hald → lệnh P08, lỗi qua `messageKey`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-010, TC-UNIT-DEVUI-017
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-11 — Panel HSL, Chi tiết, Quang học (dựng từ manifest)
- **Refs:** REQ-U03-02, REQ-U03-28, AC-U03-19
- **Depends:** T-U03-05
- **Files:** `ui/src/lib/develop/panels/{HslPanel,DetailPanel,OpticsPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/panels.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.detail.view_100`)
- **Mô tả:** HSL theo tab H/S/L hoặc theo dải (UX chọn ở T-U03-16; mặc định tab H/S/L); Chi tiết có nút "Xem 100 %" gọi `view.zoomTo('actual')` (U04); Quang học hiển thị lens khớp + `disabledReasonKey` khi không có profile; AI denoise khóa kèm lý do khi thiếu model.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-019 (help key + disabled reason)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-12 — Panel Đường cong + Color grading (gắn curve editor & wheel)
- **Refs:** REQ-U03-18, REQ-U03-21, AC-U03-13, AC-U03-15
- **Depends:** T-U03-08, T-U03-09
- **Files:** `ui/src/lib/develop/panels/{CurvePanel,GradingPanel}.svelte`, `ui/src/lib/develop/panels/register.ts`, `ui/tests/develop/curvePanel.test.ts`
- **Mô tả:** Đăng ký `edit.curve`, `edit.grading` (minLevel `advanced`), nút đặt lại section.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-013 (tích hợp panel)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-13 — Công cụ trên ảnh: eyedropper WB + TAT HSL
- **Refs:** REQ-U03-23, REQ-U03-24, AC-U03-16
- **Depends:** T-U03-10, T-U04-05, T-P07-11
- **Files:** `ui/src/lib/develop/tools/{WbPicker.ts,HslTat.ts}`, `ui/tests/develop/tools.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.wb.picker`, `edit.wb.picker_out_of_range`, `edit.hsl.tat` nếu P05/P07 chưa thêm)
- **Mô tả:** Cài `CanvasTool` vào `CanvasToolHost` (U04); tọa độ chuẩn hóa; Esc thoát; TAT dùng `dev_color_sample` + `hsl_tat_patch` + committer `coalesceKey "tat"`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-016
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U03-14 — Công cụ Crop/Straighten + panel Crop
- **Refs:** REQ-U03-27, AC-U03-18, IMP-UI-009
- **Depends:** T-U03-13
- **Files:** `ui/src/lib/develop/tools/CropTool.ts`, `ui/src/lib/develop/panels/CropPanel.svelte`, `ui/tests/develop/crop.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.crop.tool`, `edit.crop.grid_overlay`)
- **Mô tả:** Khung + 8 tay nắm + lưới 1/3, khóa tỉ lệ, `fit_crop`/`geom_rotate` của P10, straighten từ đoạn kéo (±0,1°), patch khi thả; tương đương bàn phím bằng ô số trong panel; yêu cầu U04 hiện khung chưa crop (`wantsUncropped`).
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-DEVUI-018
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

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
- **Trạng thái:** Todo

## T-U03-16 — Review UX/a11y + verification + RTM
- **Refs:** REQ-U03-29, AC-U03-19, Q-U03-01…09
- **Depends:** T-U03-15
- **Files:** `specs/features/SPEC-U03-develop-panels-controls/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review theo spec + constitution; UX duyệt vùng histogram, tab HSL, phím mới; đóng câu hỏi mở hoặc chuyển CHG.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
  - [ ] Ký UX Lead
- **Trạng thái:** Todo
