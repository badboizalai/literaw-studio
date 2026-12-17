---
id: VER-R04
spec: SPEC-R04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R04 (Mắt, răng, môi)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R04-01 | REQ-R04-01, REQ-R04-19 | TC-UNIT-FEAT-001, TC-UNIT-FEAT-002 | Chưa chạy | |
| AC-R04-02 | REQ-R04-02, REQ-R04-15 | TC-INT-FEAT-001, TC-GOLD-FEAT-001 | Chưa chạy | |
| AC-R04-03 | REQ-R04-03, REQ-R04-09 | TC-UNIT-EYE-001, TC-UNIT-EYE-002 | Chưa chạy | |
| AC-R04-04 | REQ-R04-04 | TC-UNIT-EYE-003 | Chưa chạy | |
| AC-R04-05 | REQ-R04-05, REQ-R04-09 | TC-UNIT-EYE-004, TC-GOLD-EYE-001 | Chưa chạy | |
| AC-R04-06 | REQ-R04-06 | TC-UNIT-EYE-005 | Chưa chạy | |
| AC-R04-07 | REQ-R04-07, REQ-R04-13 | TC-INT-FEAT-002 | Chưa chạy | |
| AC-R04-08 | REQ-R04-08, REQ-R04-09 | TC-UNIT-TEETH-001, TC-GOLD-TEETH-001 | Chưa chạy | |
| AC-R04-09 | REQ-R04-10, REQ-R04-11 | TC-UNIT-LIP-001, TC-GOLD-LIP-001 | Chưa chạy | |
| AC-R04-10 | REQ-R04-12 | TC-INT-FEAT-003 | Chưa chạy | |
| AC-R04-11 | REQ-R04-14 | TC-INT-FEAT-004 | Chưa chạy | |
| AC-R04-12 | REQ-R04-16 | TC-GOLD-FEAT-002, TC-UNIT-FEAT-003 | Chưa chạy | |
| AC-R04-13 | REQ-R04-17 | TC-PERF-FEAT-001 | Chưa chạy | |
| AC-R04-14 | REQ-R04-18 | TC-GOLD-FEAT-003, TC-E2E-FEAT-001 | Chưa chạy | |
| AC-R04-15 | REQ-R04-20 | TC-E2E-FEAT-002 | Chưa chạy | |
| AC-R04-16 | REQ-R04-21 | TC-INT-FEAT-005 | Chưa chạy | |
| (contract) | L* ↔ L Oklab, thống kê tất định | TC-UNIT-FEAT-004 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Phần R04 frame preview/mặt | ≤ 2 ms Tier B | | | |
| Thống kê lần đầu/mặt | ≤ 8 ms Tier B | | | |
| Export 24MP phần R04 | ≤ 0,15 s Tier B | | | |
| VRAM đỉnh R04 @61MP | ≤ 32 MB | | | |
| Trần cứng (bảng §5 contract) | 100 % ca | | | |
| Bias Monk (hiệu quả tương đối / Δh iris) | ≤ 5 điểm % / ≤ 1° | | | |

## 3. Golden/Ảnh
- Golden mới: `golden/features/` (G3 × level 1–3, SYN) — người duyệt: ___
- Báo cáo BAP + red-flag checklist (chỉ ảnh có release): ___
- Báo cáo spike Frangi (T-R04-02): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#mat-rang-moi`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q8 (spec §9); DEC đề xuất R4-1, R6-2.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
