---
id: VER-R07
spec: SPEC-R07
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R07 (Chỉnh dáng thân)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R07-01 | REQ-R07-01, REQ-R07-24 | TC-UNIT-BODY-001, TC-INT-BODY-001 | Chưa chạy | |
| AC-R07-02 | REQ-R07-02, REQ-R07-03 | TC-UNIT-BODY-002, TC-E2E-BODY-001 | Chưa chạy | |
| AC-R07-03 | REQ-R07-04, REQ-R07-05 | TC-INT-BODY-002, TC-E2E-BODY-002 | Chưa chạy | |
| AC-R07-04 | REQ-R07-06, REQ-R07-07 | TC-UNIT-BODY-003, TC-GOLD-BODY-001 | Chưa chạy | |
| AC-R07-05 | REQ-R07-08, REQ-R07-09, REQ-R07-12 | TC-UNIT-BODY-004, TC-UNIT-BODY-005, TC-E2E-BODY-003 | Chưa chạy | |
| AC-R07-06 | REQ-R07-10 | TC-UNIT-BODY-006 | Chưa chạy | |
| AC-R07-07 | REQ-R07-11, REQ-R07-19 | TC-GOLD-BODY-002, TC-UNIT-BODY-007 | Chưa chạy | |
| AC-R07-08 | REQ-R07-13, REQ-R07-14 | TC-UNIT-BODY-008, TC-GOLD-BODY-003 | Chưa chạy | |
| AC-R07-09 | REQ-R07-15, REQ-R07-16 | TC-UNIT-BODY-009, TC-INT-BODY-003 | Chưa chạy | |
| AC-R07-10 | REQ-R07-17 | TC-INT-BODY-004, TC-E2E-BODY-004 | Chưa chạy | |
| AC-R07-11 | REQ-R07-18 | TC-INT-BODY-005 | Chưa chạy | |
| AC-R07-12 | REQ-R07-20 | TC-INT-BODY-006, TC-GOLD-BODY-004 | Chưa chạy | |
| AC-R07-13 | REQ-R07-21 | TC-PERF-BODY-001 | Chưa chạy | |
| AC-R07-14 | REQ-R07-22 | TC-GOLD-BODY-005, TC-E2E-BODY-005 | Chưa chạy | |
| AC-R07-15 | REQ-R07-23 | TC-E2E-BODY-006 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Giải MLS lưới 65×129/lớp | ≤ 4 ms CPU Tier B | | | |
| Lấy biên từ mask | ≤ 2 ms CPU | | | |
| Frame khi kéo slider | p95 ≤ 16/33/60 ms (A/B/C) | | | |
| Số pass resample N15 | không đổi so với chỉ R05 | | | |
| Trần tuyệt đối eo/hông/chân | 6/6/5 % ± 5 % tương đối | | | |
| Độ cong đường nền (`protect_lines`) | ≤ 2 px gate / ≤ 1 px mục tiêu | | | |
| `oob_px` sau giới hạn | 0 | | | |
| Bias vóc dáng/giới/trang phục/Monk | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `golden/body/` (SYN-BODY, SYN-BODY-LINES, G-BODY) — người duyệt: ___
- Báo cáo spike T-R07-02 (σ dải, lưới, neo mép dưới): ___
- Báo cáo BAP + bias (T-R07-09): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `retouch.body.*`  - [ ] tooltip ≤ 80 ký tự, văn bản trung tính  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#dang-than`  - [ ] bàn phím (guide + slider)/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Spec ngoài 1.0 (v1.1) — giữ Draft tới khi PO chốt Q-16 (đề xuất).
- Câu hỏi mở Q1–Q10 (spec §9); DEC-115…DEC-119 (đề xuất) chờ ghi vào `06_CONSISTENCY_DECISIONS.md`.
- Pose model: chưa có dòng ma trận license — REQ-R07-04 chỉ kiểm bằng mock.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
