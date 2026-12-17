---
id: VER-P09
spec: SPEC-P09
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P09

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P09-01 | REQ-P09-01, -02 | TC-UNIT-DET-001 | Chưa chạy | |
| AC-P09-02 | REQ-P09-03 | TC-UNIT-DET-002 | Chưa chạy | |
| AC-P09-03 | REQ-P09-04, -05 | TC-GOLD-DET-001 | Chưa chạy | |
| AC-P09-04 | REQ-P09-06, -10 | TC-INT-DET-001 | Chưa chạy | |
| AC-P09-05 | REQ-P09-07, -08, -09 | TC-UNIT-DET-003 | Chưa chạy | |
| AC-P09-06 | REQ-P09-11 | TC-UNIT-DET-004 | Chưa chạy | |
| AC-P09-07 | REQ-P09-12 | TC-INT-DET-002 | Chưa chạy | |
| AC-P09-08 | REQ-P09-13, -14, -15 | TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-019, TC-GOLD-DET-002 | Chưa chạy | |
| AC-P09-09 | REQ-P09-16 | TC-PERF-DET-001 | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-DET-005 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N04N @L0 24MP (A/B/C) | 12 / 30 / 90 ms | | | |
| N04N @L2 | 1 / 3 / 9 ms | | | |
| Ước lượng nhiễu | ≤ 40 ms | | | |
| N10D @L0 | 4 / 10 / 30 ms | | | |
| Kéo slider → frame p95 | 16 / 33 / 60 ms | | | |
| PSNR · chroma std · halo | +≥ 3 dB · −≥ 90 % · ≤ 3 ΔL* | | | |

## 3. Golden/Ảnh
- TC-GOLD-DET-001/002 — người duyệt Imaging: ___
- Spike S-P09-1 (hằng số): k_Y = ___, k_C = ___, g = ___, τ = ___, t = ___; người duyệt: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.detail.*` mới  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `06-chi-tiet`  - [ ] Alt xem mask có phím thay thế

## 5. Hiến chương
- [ ] Điều 4.1, 4.3, 4.4, 9 (clean-room), 10 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P09-03…07 còn mở (Q-P09-01, -02 đã đóng bởi CHG-005); T-P09-08 đã mở khoá (CHG-005).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___
