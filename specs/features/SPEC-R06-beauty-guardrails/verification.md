---
id: VER-R06
spec: SPEC-R06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R06-01 | REQ-R06-01, REQ-R06-02 | TC-UNIT-GRD-001 | Chưa chạy | |
| AC-R06-02 | REQ-R06-03, REQ-R06-04 | TC-UNIT-GRD-002 | Chưa chạy | |
| AC-R06-03 | REQ-R06-05, REQ-R06-06 | TC-UNIT-GRD-003 | Chưa chạy | |
| AC-R06-04 | REQ-R06-07, REQ-R06-08 | TC-UNIT-GRD-004 | Chưa chạy | |
| AC-R06-05 | REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-13 | TC-UNIT-GRD-005 | Chưa chạy | |
| AC-R06-06 | REQ-R06-12 | TC-INT-GRD-001 | Chưa chạy | |
| AC-R06-07 | REQ-R06-14 | TC-UNIT-GRD-006 | Chưa chạy | |
| AC-R06-08 | REQ-R06-15, REQ-R06-17 | TC-INT-GRD-002, TC-E2E-GRD-001 | Chưa chạy | |
| AC-R06-09 | REQ-R06-16, REQ-R06-26 | TC-E2E-GRD-002, TC-UNIT-GRD-007 | Chưa chạy | |
| AC-R06-10 | REQ-R06-18, REQ-R06-24 | TC-E2E-GRD-003, TC-PERF-GRD-001 | Chưa chạy | |
| AC-R06-11 | REQ-R06-19 | TC-INT-GRD-003 | Chưa chạy | |
| AC-R06-12 | REQ-R06-20 | TC-INT-GRD-004, TC-E2E-GRD-004 | Chưa chạy | |
| AC-R06-13 | REQ-R06-21, REQ-R06-22 | TC-UNIT-GRD-008, TC-UNIT-GRD-009 | Chưa chạy | |
| AC-R06-14 | REQ-R06-23 | TC-UNIT-GRD-010 | Chưa chạy | |
| AC-R06-15 | REQ-R06-25 | TC-GOLD-GRD-001 | Chưa chạy | |
| AC-R06-16 | REQ-R06-27 | TC-INT-GRD-005 | Chưa chạy | |
| AC-R06-17 | REQ-R06-28 | TC-GOLD-GRD-002 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| `evaluate` 16 mặt | ≤ 1 ms Tier B | | | |
| Thả control → cảnh báo | ≤ 300 ms | | | |
| Ảnh hưởng frame preview (p95) | ≤ 0,5 ms | | | |
| `skin_line_dev_deg`/mặt | ≤ 0,5 ms | | | |
| RAM | ≤ 2 MB | | | |
| Bias tỉ lệ G-01/02/05/12 | ≤ 5 điểm % (mục tiêu 3) | | | |
| Tỉ lệ G-06 ảnh gốc | ≤ 5 %, chênh ≤ 5 điểm % | | | |
| BAP mặc định ngữ cảnh không vàng/đỏ | ≥ 95 % | | | |

## 3. Golden/Ảnh
- Bộ eval Monk (≥ 30 mặt/nhóm): ___
- Báo cáo BAP 6 ngữ cảnh: ___
- Spike G-06 vectorscope: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `retouch.guard.*`  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `09-preset-va-ngu-canh#canh-bao-lam-dep`  - [ ] aria-live, bàn phím, không chỉ màu

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.2, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q11 (spec §9); DEC đề xuất R6-1..R6-4.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
