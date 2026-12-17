---
id: VER-R05
spec: SPEC-R05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R05 (Liquify theo khuôn mặt)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R05-01 | REQ-R05-01, REQ-R05-26 | TC-UNIT-LIQ-001, TC-INT-LIQ-001 | Chưa chạy | |
| AC-R05-02 | REQ-R05-02, REQ-R05-03 | TC-UNIT-LIQ-002 | Chưa chạy | |
| AC-R05-03 | REQ-R05-04 | TC-UNIT-LIQ-003, TC-GOLD-LIQ-001 | Chưa chạy | |
| AC-R05-04 | REQ-R05-05, REQ-R05-06 | TC-UNIT-LIQ-004, TC-UNIT-LIQ-005 | Chưa chạy | |
| AC-R05-05 | REQ-R05-07 | TC-UNIT-LIQ-006, TC-E2E-LIQ-001 | Chưa chạy | |
| AC-R05-06 | REQ-R05-08 | TC-UNIT-LIQ-007 | Chưa chạy | |
| AC-R05-07 | REQ-R05-09, REQ-R05-10 | TC-UNIT-LIQ-008, TC-INT-LIQ-002 | Chưa chạy | |
| AC-R05-08 | REQ-R05-11 | TC-INT-LIQ-003, TC-E2E-LIQ-002 | Chưa chạy | |
| AC-R05-09 | REQ-R05-12, REQ-R05-13, REQ-R05-14 | TC-UNIT-LIQ-009, TC-GOLD-LIQ-002 | Chưa chạy | |
| AC-R05-10 | REQ-R05-15 | TC-INT-LIQ-004 | Chưa chạy | |
| AC-R05-11 | REQ-R05-16, REQ-R05-17 | TC-E2E-LIQ-003, TC-UNIT-LIQ-010 | Chưa chạy | |
| AC-R05-12 | REQ-R05-18, REQ-R05-19 | TC-GOLD-LIQ-003, TC-UNIT-LIQ-011 | Chưa chạy | |
| AC-R05-13 | REQ-R05-20 | TC-INT-LIQ-005, TC-GOLD-LIQ-004 | Chưa chạy | |
| AC-R05-14 | REQ-R05-21 | TC-PERF-LIQ-001, TC-PERF-LIQ-002 | Chưa chạy | |
| AC-R05-15 | REQ-R05-22 | TC-E2E-LIQ-004 | Chưa chạy | |
| AC-R05-16 | REQ-R05-23 | TC-INT-LIQ-006 | Chưa chạy | |
| AC-R05-17 | REQ-R05-24 | TC-GOLD-LIQ-005, TC-E2E-LIQ-005 | Chưa chạy | |
| AC-R05-18 | REQ-R05-25 | TC-E2E-LIQ-006 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Giải MLS lưới 65²/mặt | ≤ 3 ms CPU Tier B | | | |
| Warp preview fit-screen | ≤ 4 ms Tier B | | | |
| Liquify tay dab → frame | ≤ 16,7 ms Tier B (≥ 60 FPS) | | | |
| Export 24MP phần R05 | ≤ 0,12 s Tier B | | | |
| Phát hiện đoạn thẳng | ≤ 40 ms/ảnh | | | |
| VRAM đỉnh R05 @61MP | ≤ 64 MB | | | |
| Trần tuyệt đối (9 slider) | ± 5 % tương đối | | | |
| id_drift sau giới hạn | ≤ 0,05 | | | |
| Độ cong đường nền (protect_lines) | ≤ 1 px | | | |
| Bias Monk (% đổi bộ phận, tỉ lệ limited) | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `golden/liquify/` (50 mặt, SYN-LINES, G3 level 3) — người duyệt: ___
- Báo cáo spike T-R05-02 (similarity vs rigid vs TPS, lưới, ε): ___
- Báo cáo spike ngưỡng nhận diện T-R05-04 (id_drift ↔ embedding): ___
- Báo cáo BAP (tự nhiên, nhận ra người, theo nhóm Monk): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip (thang mới)  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#liquify-mat`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q12 (spec §9); DEC đề xuất R5-1, R5-2, R5-3.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
