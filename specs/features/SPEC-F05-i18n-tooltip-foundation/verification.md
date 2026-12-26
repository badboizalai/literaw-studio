---
id: VER-F05
spec: SPEC-F05
status: Draft
date: 2026-12-26
---
# Báo cáo kiểm chứng — SPEC-F05

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F05-01 | REQ-F05-01 | TC-UNIT-I18N-005, TC-E2E-I18N-001, TC-PERF-I18N-001, TC-UNIT-TIP-004 | -005 đạt (T-F05-06, `ui/src/lib/i18n/i18n.svelte.test.ts`); TIP-004 đạt (T-F05-12, `ui/src/lib/help/help.test.ts`); E2E-I18N-001, PERF-I18N-001: `e2e/i18n/locale.spec.ts` (T-F05-16), chạy ở job CI `web`, chưa chạy local | PR #196 |
| AC-F05-02 | REQ-F05-02 | TC-UNIT-I18N-006 | Đạt ở mức unit (T-F05-06, -006); lưu thật chờ command `settings_set` | PR #196 |
| AC-F05-03 | REQ-F05-03, -08 | TC-UNIT-I18N-001, TC-UNIT-I18N-002 | Đạt (T-F05-02, vitest 28/28) | |
| AC-F05-04 | REQ-F05-04, -05 | TC-UNIT-I18N-011, -012, -013 | -011 đạt (T-F05-02); -012, -013 đạt (T-F05-03, `tools/i18n-check/tests/rules.test.ts`); dữ liệu thật: 0 lỗi length/anchor | |
| AC-F05-05 | REQ-F05-06 | TC-UNIT-I18N-003 | Đạt (T-F05-05: escape ICU cho 2 key × 2 locale, bật `schema.enforce` và `placeholder.enforce` = `error`, 0 lỗi trên dữ liệu thật, vitest 48/48) | |
| AC-F05-06 | REQ-F05-07 | TC-UNIT-I18N-007, TC-UNIT-I18N-010 | Đạt (T-F05-06, -007, -010) | PR #196 |
| AC-F05-07 | REQ-F05-09, -10 | TC-UNIT-I18N-014 | Đạt (ESLint T-F05-09: `no-literal-ui-string.test.ts`; `SRC-DIACRITIC` T-F05-10: `tools/i18n-check/tests/source-diacritic.test.ts`, 64/64 vitest; `pnpm -C ui lint` xanh) | |
| AC-F05-08 | REQ-F05-11 | TC-UNIT-TIP-001 (cần sửa mô tả theo Q-F05-01), TC-UNIT-I18N-015 | TC-UNIT-I18N-015 đạt (T-F05-10: `tools/eslint-plugin-literaw/tests/require-help-key.test.ts`, 108/108 vitest; `pnpm -C ui lint` xanh); kiểm kiểu `ToolKey` đạt qua `keys.gen.ts` (T-F05-07, PR #15) và `use:help` (T-F05-12, PR #201); mô tả TC-UNIT-TIP-001 trong `docs/08-qa` chờ cập nhật theo Q-F05-01 | PR #15, PR #30, PR #201 |
| AC-F05-09 | REQ-F05-12 | TC-UNIT-TIP-003, TC-E2E-TIP-001 | TC-UNIT-TIP-003 pass; TC-E2E-TIP-001: `e2e/help/tooltip.spec.ts` (T-F05-16; Chromium, slider panel Chi tiết, Shift+Tab), chạy ở job CI `web`, chưa chạy local | |
| AC-F05-10 | REQ-F05-13, -14 | TC-UNIT-TIP-006, TC-UNIT-TIP-007 | TC-UNIT-TIP-006, -007 đạt (T-F05-12, `ui/src/lib/help/help.test.ts`) | |
| AC-F05-11 | REQ-F05-15 | TC-UNIT-TIP-008 | Pass (unit, TC-UNIT-TIP-008) | |
| AC-F05-12 | REQ-F05-16, -17 | TC-UNIT-TIP-005, TC-E2E-TIP-002 | TC-UNIT-TIP-005 đạt ở mức unit (T-F05-12: role/aria, lý do disabled, chọn phía đặt); axe-core, vị trí thật (TC-E2E-TIP-002): `e2e/help/tooltip.spec.ts` (T-F05-16), chạy ở job CI `web`, chưa chạy local | |
| AC-F05-13 | REQ-F05-18 | TC-UNIT-TIP-009 | Pass (unit, TC-UNIT-TIP-009; binding cài đặt T-F05-13, `ui/src/lib/help/settings-binding.test.ts`) | |
| AC-F05-01 (ràng buộc locale) | REQ-F05-01 | TC-UNIT-TIP-004 | Đạt (T-F05-13, `ui/src/lib/i18n/settings-binding.test.ts`: đổi locale từ cài đặt không ghi ngược) | |
| AC-F05-14 | REQ-F05-19 | TC-UNIT-I18N-004 | Pass (unit, T-F05-08: số, ngày, byte theo vi-VN/en-US) | |
| AC-F05-15 | REQ-F05-20 | TC-UNIT-I18N-009, TC-E2E-I18N-002 | -009 đạt (T-F05-02); TC-E2E-I18N-002: `e2e/i18n/locale.spec.ts` (T-F05-16; ảnh đính kèm, không so baseline), chạy ở job CI `web`, chưa chạy local | |
| AC-F05-16 | REQ-F05-21, -23 | TC-UNIT-I18N-010, TC-E2E-I18N-002 | -010 đạt (meta: T-F05-02; nạp `zh`: T-F05-06; vi-XA `pseudo.test.ts` + demo `zh-CN`: T-F05-15); TC-E2E-I18N-002: `e2e/i18n/locale.spec.ts` (T-F05-16), chạy ở job CI `web`, chưa chạy local | PR #196 |
| AC-F05-17 | REQ-F05-22 | TC-INT-I18N-001 | Đạt (2/2, Tauri mock): tiêu đề hộp thoại theo locale đã lưu và đổi qua `settings://changed`; tra key và thay tham số native. | `cargo test -p literaw-app --test i18n_native` |
| AC-F05-18 | REQ-F05-24 | TC-UNIT-I18N-008, TC-UNIT-I18N-016 | Đạt (T-F05-04, `tools/i18n-check/tests/orphan-glossary.test.ts`, vitest 56/56); `_glossary_rules.json` 27 thuật ngữ từ `05_GLOSSARY.md`, mức warn tới string freeze (12 cảnh báo trên `locales/vi.json`) | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-I18N-011…017 (017: `tooltip.mode` on/shift/off + `delay_ms` mặc định 400, CHG-009), TC-UNIT-TIP-007…009, TC-INT-I18N-001, TC-E2E-I18N-001…002, TC-E2E-TIP-001…002, TC-PERF-I18N-001. Sửa mô tả TC-UNIT-TIP-001 (key `tooltip.<id>.title/.desc` → `<module>.<tool>.<field>.{label,tooltip_short,tooltip_long,guide_anchor}`).

**Tổng hợp AC:** 12/18 đạt đầy đủ ở mức unit/int (AC-F05-03…08, -10, -11, -13, -14, -17, -18); 6/18 đạt một phần (AC-F05-01, -09, -12, -15, -16 có E2E/timing/axe-core trong `e2e/i18n/locale.spec.ts` và `e2e/help/tooltip.spec.ts` chạy ở job CI `web`, chưa chạy local vì thiếu `libnspr4.so`; AC-F05-02 đạt unit, lưu thật chờ command `settings_set`).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| setLocale → DOM yên p95 | ≤ 200 ms | chưa đo trên Tier B (có `TC-PERF-I18N-001` trong `e2e/i18n/locale.spec.ts`, chạy ở CI `web`) | Tier B | Chưa đo |
| Tooltip tầng 1 | 400 ± 50 ms | đạt unit fake-timer (`TC-UNIT-TIP-003`); E2E timing chạy ở CI `web` | Tier B | Một phần |
| Tooltip tầng 2 sau trigger | ≤ 100 ms | đạt unit (`TC-UNIT-TIP-007`); E2E timing chạy ở CI `web` | Tier B | Một phần |
| Messages vi+en gzip | ≤ 120 KB | 92,6 KB (94.813 B, `gzip -c locales/vi.json locales/en.json`) | build | Đạt |
| `t()` | ≤ 2 µs | chưa chạy Vitest bench | CI | Chưa đo |
| `i18n:check` | ≤ 10 s | chạy ở job CI `i18n` | CI | Chờ log CI |

## 3. Golden/Ảnh
- Screenshot vi / en / vi-XA của màn chính (artefact Playwright) — người duyệt: UX Lead.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key  - [x] tooltip (khung + key settings)  - [ ] guide anchor `01-bat-dau-nhanh#doi-ngon-ngu` (đã có), `#goi-y-khi-di-chuot` (chưa có trong `docs/05-ux/user-guide/vi/01-bat-dau-nhanh.md`)  - [ ] bàn phím/tương phản/axe 0 lỗi (unit đạt; axe-core chạy ở CI `web`)

## 5. Hiến chương
- [x] Điều 1, 5, 6, 8, 10, 11, 13 đạt (kiểm tra tự động qua `i18n-check`, ESLint, `i18n_native`, không CDN/telemetry)

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike T-F05-01 (nhánh `spike/f05-paraglide`, CHG-010): **Chọn A — Paraglide JS 3.5.1** (giữ ADR-008). Đáp ứng 5/5 tiêu chí trên 767 key thật với điều kiện: (1) `@inlang/plugin-icu1` (1.3.12) + bước `flatten.mjs` build-time (giữ `locales/*.json` lồng làm nguồn chân lý); (2) cấm `@inlang/plugin-i18next` (gộp `_short`/`_long` thành context); (3) plugin cài từ npm có ghim phiên bản, trỏ cục bộ, cấm URL CDN; (4) escape ICU `'{'` cho 2 key `{name}_{seq:3}` (`export.file.naming.tooltip_long`, `batch.rename.pattern.tooltip_long`) ở T-F05-05; (5) bundle tra động 45,5 KB gz vs i18next+ICU 66,3 KB gz. Đã ghi chú vào ADR-008.
- Q-F05-01…09: đã đóng toàn bộ (Q-F05-03 xác nhận ở T-F05-01).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [x] V-Q-F05-03: Spike T-F05-01 (nhánh `spike/f05-paraglide`, CHG-010): Paraglide JS 3.5.1 đạt 5/5 tiêu chí với `@inlang/plugin-icu1` + flatten build-time; giữ Paraglide (A) và đã ghi chú ADR-008.
- [ ] V-Q-F05-06: Khi guide en đủ (S2): nâng rule anchor en từ warn lên error.
