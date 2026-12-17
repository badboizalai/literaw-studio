---
id: VER-L05
spec: SPEC-L05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L05 (Lens blur theo độ sâu)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-L05-01 | REQ-L05-01, REQ-L05-11, REQ-L05-20 | TC-UNIT-LBL-001, TC-INT-LBL-001 | Chưa chạy | |
| AC-L05-02 | REQ-L05-02, REQ-L05-03, REQ-L05-06 | TC-UNIT-LBL-002, TC-UNIT-LBL-003 | Chưa chạy | |
| AC-L05-03 | REQ-L05-04, REQ-L05-05 | TC-INT-LBL-002 | Chưa chạy | |
| AC-L05-04 | REQ-L05-07, REQ-L05-08 | TC-GOLD-LBL-001, TC-UNIT-LBL-004 | Chưa chạy | |
| AC-L05-05 | REQ-L05-09, REQ-L05-10 | TC-UNIT-LBL-005, TC-GOLD-LBL-002 | Chưa chạy | |
| AC-L05-06 | REQ-L05-12 | TC-GOLD-LBL-003 | Chưa chạy | |
| AC-L05-07 | REQ-L05-13 | TC-INT-LBL-003, TC-GOLD-LBL-004 | Chưa chạy | |
| AC-L05-08 | REQ-L05-14, REQ-L05-17 | TC-PERF-LBL-001, TC-E2E-LBL-001 | Chưa chạy | |
| AC-L05-09 | REQ-L05-15 | TC-INT-LBL-004, TC-E2E-LBL-002 | Chưa chạy | |
| AC-L05-10 | REQ-L05-16 | TC-INT-LBL-005 | Chưa chạy | |
| AC-L05-11 | REQ-L05-18 | TC-GOLD-LBL-005 | Chưa chạy | |
| AC-L05-12 | REQ-L05-19 | TC-E2E-LBL-003 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N15B preview fit-screen | ≤ 6/12/25 ms (A/B/C) | | | |
| Dựng D nguồn `layers` | ≤ 10 ms CPU | | | |
| Export 24MP phần N15B | ≤ 1,5 s Tier B | | | |
| VRAM preview / export tile | ≤ 160 MB / ≤ 256 MB @61MP | | | |
| CPU vs GPU | ΔE00 mean ≤ 0,3, p95 ≤ 1,0 | | | |
| Tile vs full | ΔE00 max ≤ 0,1 | | | |
| Preview vs export | ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98 | | | |
| Chủ thể nét / lan màu viền | ΔE00 ≤ 0,5 / p95 ≤ 2 | | | |
| Bias lỗi viền Monk | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `golden/lens_blur/` (SYN-DOF, bokeh hình, G-DOF) — người duyệt: ___
- Báo cáo spike T-L05-02 (K, mip vs separable vs gather): ___
- Báo cáo so sánh `layers` vs `ai_depth` dev_only (T-L05-08) cho PO/Legal: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `effects.lens_blur.*`  - [ ] tooltip ≤ 80 ký tự, ghi rõ "mô phỏng"  - [ ] guide `09-hieu-ung#xoa-phong`  - [ ] bàn phím (điểm nét)/tương phản overlay

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Spec ngoài 1.0 (v1.1) — giữ Draft tới khi PO chốt Q-17 (đề xuất).
- Câu hỏi mở Q1–Q8 (spec §9); DEC-120…DEC-124 (đề xuất) chờ ghi vào `06_CONSISTENCY_DECISIONS.md`.
- Model độ sâu: YELLOW — REQ-L05-04 chỉ kiểm bằng mock tới khi Legal duyệt.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
