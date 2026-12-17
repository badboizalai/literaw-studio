---
id: VER-F05
spec: SPEC-F05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-F05

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F05-01 | REQ-F05-01 | TC-UNIT-I18N-005, TC-E2E-I18N-001, TC-PERF-I18N-001, TC-UNIT-TIP-004 | Chưa chạy | |
| AC-F05-02 | REQ-F05-02 | TC-UNIT-I18N-006 | Chưa chạy | |
| AC-F05-03 | REQ-F05-03, -08 | TC-UNIT-I18N-001, TC-UNIT-I18N-002 | Đạt (T-F05-02, vitest 28/28) | |
| AC-F05-04 | REQ-F05-04, -05 | TC-UNIT-I18N-011, -012, -013 | -011 đạt (T-F05-02); -012, -013 đạt (T-F05-03, `tools/i18n-check/tests/rules.test.ts`); dữ liệu thật: 0 lỗi length/anchor | |
| AC-F05-05 | REQ-F05-06 | TC-UNIT-I18N-003 | TC-UNIT-I18N-003 pass (T-F05-03, rules.test.ts); dữ liệu thật FAIL như dự kiến: 2 key × 2 locale (`batch.rename.pattern.tooltip_long`, `export.file.naming.tooltip_long`, `{seq:3}`), mức warn tới T-F05-05 | |
| AC-F05-06 | REQ-F05-07 | TC-UNIT-I18N-007, TC-UNIT-I18N-010 | Chưa chạy | |
| AC-F05-07 | REQ-F05-09, -10 | TC-UNIT-I18N-014 | Chưa chạy | |
| AC-F05-08 | REQ-F05-11 | TC-UNIT-TIP-001 (cần sửa mô tả theo Q-F05-01), TC-UNIT-I18N-015 | Chưa chạy | |
| AC-F05-09 | REQ-F05-12 | TC-UNIT-TIP-003, TC-E2E-TIP-001 | TC-UNIT-TIP-003 pass; E2E chưa chạy | |
| AC-F05-10 | REQ-F05-13, -14 | TC-UNIT-TIP-006, TC-UNIT-TIP-007 | Chưa chạy | |
| AC-F05-11 | REQ-F05-15 | TC-UNIT-TIP-008 | Pass (unit, TC-UNIT-TIP-008) | |
| AC-F05-12 | REQ-F05-16, -17 | TC-UNIT-TIP-005, TC-E2E-TIP-002 | Chưa chạy | |
| AC-F05-13 | REQ-F05-18 | TC-UNIT-TIP-009 | Pass (unit, TC-UNIT-TIP-009) | |
| AC-F05-14 | REQ-F05-19 | TC-UNIT-I18N-004 | Chưa chạy | |
| AC-F05-15 | REQ-F05-20 | TC-UNIT-I18N-009, TC-E2E-I18N-002 | -009 đạt (T-F05-02); E2E chưa chạy | |
| AC-F05-16 | REQ-F05-21, -23 | TC-UNIT-I18N-010, TC-E2E-I18N-002 | -010 (phần meta) đạt (T-F05-02); E2E chưa chạy | |
| AC-F05-17 | REQ-F05-22 | TC-INT-I18N-001 | Chưa chạy | |
| AC-F05-18 | REQ-F05-24 | TC-UNIT-I18N-008, TC-UNIT-I18N-016 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-I18N-011…017 (017: `tooltip.mode` on/shift/off + `delay_ms` mặc định 400, CHG-009), TC-UNIT-TIP-007…009, TC-INT-I18N-001, TC-E2E-I18N-001…002, TC-E2E-TIP-001…002, TC-PERF-I18N-001. Sửa mô tả TC-UNIT-TIP-001 (key `tooltip.<id>.title/.desc` → `<module>.<tool>.<field>.{label,tooltip_short,tooltip_long,guide_anchor}`).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| setLocale → DOM yên p95 | ≤ 200 ms | | Tier B | |
| Tooltip tầng 1 | 400 ± 50 ms | | Tier B | |
| Tooltip tầng 2 sau trigger | ≤ 100 ms | | Tier B | |
| Messages vi+en gzip | ≤ 120 KB | | build | |
| `t()` | ≤ 2 µs | | CI | |
| `i18n:check` | ≤ 10 s | | CI | |

## 3. Golden/Ảnh
- Screenshot vi / en / vi-XA của màn chính (artefact Playwright) — người duyệt: UX Lead.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip (khung + key settings)  - [ ] guide anchor `01-bat-dau-nhanh#doi-ngon-ngu`, `#goi-y-khi-di-chuot`  - [ ] bàn phím/tương phản/axe 0 lỗi

## 5. Hiến chương
- [ ] Điều 1, 5, 6, 8, 10, 11, 13 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike T-F05-01 (A Paraglide / B i18next): (điền)
- Q-F05-01…09: (trạng thái)

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q-F05-03: Spike T-F05-01: Paraglide hỗ trợ JSON lồng nhau, tra key động, ICU plural, `setLocale` không reload; ngược lại chuyển i18next.
- [ ] V-Q-F05-06: Khi guide en đủ (S2): nâng rule anchor en từ warn lên error.
