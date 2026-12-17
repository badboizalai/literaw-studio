---
id: VER-R01
spec: SPEC-R01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R01 (Làm mịn da 4 chế độ)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R01-01 | REQ-R01-01, REQ-R01-23 | TC-UNIT-RET-001, TC-UNIT-RET-002 | Chưa chạy | |
| AC-R01-02 | REQ-R01-02 | TC-UNIT-SKIN-001, TC-UNIT-SKIN-002 | Chưa chạy | |
| AC-R01-03 | REQ-R01-03 | TC-UNIT-SKIN-003 | Chưa chạy | |
| AC-R01-04 | REQ-R01-04, REQ-R01-05 | TC-UNIT-SKIN-004, TC-UNIT-SKIN-005 | Chưa chạy | |
| AC-R01-05 | REQ-R01-06, REQ-R01-21 | TC-GOLD-DB-001, TC-UNIT-DB-001 | Chưa chạy | |
| AC-R01-06 | REQ-R01-07, REQ-R01-08, REQ-R01-09 | TC-INT-SKIN-001, TC-GOLD-SKIN-001 | Chưa chạy | |
| AC-R01-07 | REQ-R01-10, REQ-R01-11 | TC-UNIT-SKIN-006, TC-INT-SKIN-002 | Chưa chạy | |
| AC-R01-08 | REQ-R01-12 | TC-INT-SKIN-003 | Chưa chạy | |
| AC-R01-09 | REQ-R01-13, REQ-R01-14 | TC-INT-SKIN-004 | Chưa chạy | |
| AC-R01-10 | REQ-R01-15 | TC-INT-SKIN-005, TC-GOLD-SKIN-002 | Chưa chạy | |
| AC-R01-11 | REQ-R01-16 | TC-GOLD-SKIN-003, TC-UNIT-SKIN-007 | Chưa chạy | |
| AC-R01-12 | REQ-R01-17 | TC-PERF-SKIN-001, TC-PERF-SKIN-002 | Chưa chạy | |
| AC-R01-13 | REQ-R01-18 | TC-GOLD-DB-002, TC-E2E-DB-001 | Chưa chạy | |
| AC-R01-14 | REQ-R01-19 | TC-E2E-DB-002 | Chưa chạy | |
| AC-R01-15 | REQ-R01-20 | TC-INT-SKIN-006 | Chưa chạy | |
| AC-R01-16 | REQ-R01-21, REQ-R01-22 | TC-GOLD-SKIN-004 | Chưa chạy | |
| AC-R01-17 | REQ-R01-22, REQ-R01-09 | TC-E2E-SKIN-001 | Chưa chạy | |
| AC-R01-18 | REQ-R01-24 | TC-E2E-SKIN-002 | Chưa chạy | |
| AC-R01-19 | REQ-R01-25 | TC-INT-SKIN-007 | Chưa chạy | |
| (contract) | schema/params | TC-UNIT-SKIN-008 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kéo slider frame p95 | ≤ 16/33/60 ms (A/B/C) | | | |
| Lần đầu thêm lớp 24MP | ≤ 80 ms Tier B | | | |
| Render đầy đủ 24MP | ≤ 1,0 s Tier B GPU; ≤ 1,5 s CPU (A) | | | |
| TRS + metrics mỗi mặt | ≤ 5 ms Tier B | | | |
| VRAM đỉnh R01 @61MP | ≤ 96 MB | | | |
| TRS mặc định theo level | ≥ TRS_min; TB ≥ TRS_min + 0,10 | | | |
| Bias Monk (TRS / uneven) | ≤ 0,05 / ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `golden/skin/` (G3 × level 1–3 × chế độ) — người duyệt: ___
- Ảnh before/after (chỉ ảnh có release), báo cáo BAP: ___
- Báo cáo spike sai số Gauss (T-R01-02): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `06-retouch-da`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q12 (spec §9); DEC đề xuất R-1, R-2, R-3, R-4, R-5, R-6.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
