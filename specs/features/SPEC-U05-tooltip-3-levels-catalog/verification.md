---
id: VER-U05
spec: SPEC-U05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U05

> Skeleton — điền khi các task Done. Ô trống = chưa chạy.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-U05-01 | REQ-U05-01, -12, -14 | TC-E2E-HELP-001, TC-UNIT-HELP-001 | Một phần (`HelpRegistry` + overlay dev đạt; bản release không chứa overlay; `emitHelpKeys` + `pnpm build:registries` sinh `build/help-keys.json` xác định; 3 key UI còn thiếu nội dung tool-leaf; E2E-HELP-001 đã viết cho 5 module ở mức mặc định, chờ CI; chưa có UI level, chưa so với `build/help-keys.json`) | `e2e/help/help.spec.ts`, `ui/tests/help/registry.test.ts`, `tools/eslint-plugin-literaw/tests/require-help-key.test.ts` |
| AC-U05-02 | REQ-U05-02 | TC-UNIT-HELP-002 | Đạt (catalog sinh bằng `pnpm help:catalog`; rule `HELP-CATALOG-SYNC` chỉ rõ key; test so tệp đã commit chạy trong `pnpm test`; chưa nối vào `pnpm i18n:check`) | `tools/i18n-check/tests/help/catalogSync.test.ts` |
| AC-U05-03 | REQ-U05-03, -15 | TC-UNIT-HELP-003, TC-UNIT-HELP-004 | Một phần (lint `HELP-SHORTCUT` đạt ở fixture; `HelpTipBody` tầng 1 đạt; đã nối vào app qua `HelpContent.svelte`) | `tools/i18n-check/tests/help/helpRules.test.ts`, `ui/tests/help/helpTipBody.test.ts` |
| AC-U05-04 | REQ-U05-03 | TC-E2E-HELP-002 | Chưa chạy (`fixme`: chưa có control bị khóa nào hiện được tooltip) | `e2e/help/help.spec.ts` |
| AC-U05-05 | REQ-U05-04 | TC-UNIT-HELP-005 | Một phần (`parseLong` đạt; lint `HELP-LONG-STRUCT` đạt ở fixture; `HelpTipBody` hiển thị 4 khối đạt; đã nối vào app qua `HelpContent.svelte`) | `ui/tests/help/parseLong.test.ts`, `ui/tests/help/helpTipBody.test.ts`, `tools/i18n-check/tests/help/helpRules.test.ts` |
| AC-U05-06 | REQ-U05-05, -06, -08 | TC-UNIT-HELP-006, TC-E2E-HELP-003, TC-PERF-HELP-001 | Một phần (TC-UNIT-HELP-006 đạt: khung 240×150, lazy/async, alt, reduced motion theo OS; `HelpMedia` chưa nối vào `HelpTipBody`; vòng lặp WebP chưa thử trên WebView2; TC-PERF-HELP-001 đã viết (chữ tầng 2, CLS, heap), chờ CI; E2E-003 là `fixme`) | `ui/tests/help/helpMedia.test.ts`, `e2e/help/perf.spec.ts` |
| AC-U05-07 | REQ-U05-07, -13 | TC-UNIT-HELP-007 | Một phần (rule `HELP-MEDIA-*` đạt ở fixture và trên 26 tệp thật; `pnpm help:media` fail khi vi phạm; chưa nối vào `pnpm i18n:check`; `encode.sh` chưa chạy với ffmpeg/libwebp thật) | `tools/i18n-check/tests/help/media/media.test.ts` |
| AC-U05-08 | REQ-U05-09, -10 | TC-UNIT-HELP-008, TC-E2E-004 | Một phần (TC-UNIT-HELP-008 đạt: F1 lần 2 ở tầng 2 phát đúng 1 `help:open-guide`, đóng tooltip, trả focus; nút "Xem hướng dẫn" đạt; E2E TC-E2E-004 chưa chạy) | `ui/tests/help/tier3.test.ts`, `ui/src/lib/help/controller.test.ts` |
| AC-U05-09 | REQ-U05-10, -13 | TC-UNIT-I18N-013, TC-UNIT-HELP-009 | Một phần (rule đạt ở fixture; chưa nối vào `pnpm i18n:check`) | `tools/i18n-check/tests/help/helpRules.test.ts` |
| AC-U05-10 | REQ-U05-11 | TC-UNIT-HELP-010 | Một phần (rule đạt ở fixture, chưa nối vào `pnpm i18n:check`; trên nội dung thật còn 140/215 cảnh báo, mục tiêu ≤ 5 % ở S8; danh sách đã duyệt còn rỗng) | `tools/i18n-check/tests/help/anchorSemantic.test.ts` |
| AC-U05-11 | REQ-U05-16 | TC-E2E-003, TC-E2E-HELP-004 | Một phần (E2E-HELP-004 đã viết: đổi vi→en khi tầng 2 đang mở, chờ CI; chưa có media/alt) | `e2e/help/help.spec.ts` |
| AC-U05-12 | REQ-U05-17, -18 | TC-UNIT-HELP-011, TC-E2E-HELP-005 | Một phần (TC-UNIT-HELP-011 đạt cho phần anchor ở en: không lỗi kỹ thuật; phần media đạt ở TC-UNIT-HELP-006: lỗi tải thì gỡ khung, log `warn` 1 lần/key; E2E-HELP-005 mới phủ yêu cầu mở anchor, fallback là `fixme` vì chưa có U06) | `ui/tests/help/tier3.test.ts`, `ui/tests/help/helpMedia.test.ts` |
| AC-U05-13 | REQ-U05-20 | TC-E2E-HELP-006, TC-E2E-021 | Một phần (E2E-HELP-006 đã viết: aria-describedby, Tab, Esc, hover, axe; chờ CI; NVDA chưa thử) | `e2e/help/help.spec.ts` |
| AC-U05-14 | REQ-U05-19, -21 | TC-UNIT-HELP-012 | Một phần (rule đạt ở fixture; chưa nối vào `pnpm i18n:check`) | `tools/i18n-check/tests/help/helpRules.test.ts` |
| AC-U05-15 | REQ-U05-22 | TC-UNIT-HELP-013 | Một phần (TC-UNIT-HELP-013 đạt; CI đính artifact `help-coverage`; ngưỡng S4 CHƯA đạt nên gate chưa chặn PR: anchor en 3 % < 30 %, 4 trường 91 %) | `tools/i18n-check/tests/help/report.test.ts` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-HELP-001…013, TC-E2E-HELP-001…006, TC-PERF-HELP-001.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Media khung đầu p95 | ≤ 150 ms | | Tier B | |
| CLS khi media tải | 0 | | | |
| Tổng media | ≤ 8 MB | 0,19 MB (26 tệp, lớn nhất 15 992 byte) | `pnpm help:media` | Đạt |
| `i18n:check` | ≤ 10 s | | CI | |

## 3. Phủ nội dung (NFR-056)
| Sprint | 4 trường vi | 4 trường en | Anchor vi | Anchor en | Media | Link báo cáo |
|---|---|---|---|---|---|---|
| S4 | | | | | | |
| S8 | | | | | | |

## 4. i18n / A11y
- [ ] vi/en `common.tooltip.*` mới  - [ ] NVDA đọc tầng 1/2  - [ ] WCAG 1.4.13  - [ ] reduced motion  - [ ] axe

## 5. Hiến chương
- [ ] Điều 1, 3.4, 5, 6.1, 6.2, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U05-01…08 đã đóng ở CHG-0030 (spec §9); CHG-0036 (`emitHelpKeys`, slot `HelpTip`) đã duyệt và áp dụng ở T-U05-02.
- `build/help-keys.json` chưa gồm key dựng động ngoài bảng phím tắt (vd `view.zoom.{fit,actual,in,out}`); chưa có panel/`ParamMeta.i18n` nào đăng ký để dump.
- 8 key chưa đủ 4 trường vi/en (`HELP-UI-KEY` sẽ báo khi nối vào `i18n:check`): `common.button.close`, `common.button.learn_more`, `common.menu.edit.undo`, `export.action.start`, `library.file.delete`, `library.file.refresh`, `library.view.loupe`, `view.panel.left`.

## 7. Ký duyệt
QA: ___  UX Lead: ___  Content: ___  Tech Lead: ___
