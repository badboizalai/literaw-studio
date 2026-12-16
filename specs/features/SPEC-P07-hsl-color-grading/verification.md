---
id: VER-P07
spec: SPEC-P07
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P07

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P07-01 | REQ-P07-01, -02 | TC-UNIT-HSL-001 | Chưa chạy | |
| AC-P07-02 | REQ-P07-03 | TC-UNIT-CURVE-008, -009 | Chưa chạy | |
| AC-P07-03 | REQ-P07-04, -06, -07 | TC-UNIT-HSL-002 | Chưa chạy | |
| AC-P07-04 | REQ-P07-05 | TC-UNIT-HSL-003 | Chưa chạy | |
| AC-P07-05 | REQ-P07-08 | TC-UNIT-CURVE-011, TC-INT-HSL-001 | Chưa chạy | |
| AC-P07-06 | REQ-P07-09 | TC-UNIT-CURVE-010, TC-GOLD-HSL-001 | Chưa chạy | |
| AC-P07-07 | REQ-P07-10, -11 | TC-INT-HSL-002, TC-UNIT-HSL-004 | Chưa chạy | |
| AC-P07-08 | REQ-P07-12 | TC-UNIT-CURVE-013 | Chưa chạy | |
| AC-P07-09 | REQ-P07-13 | TC-UNIT-CG-001 | Chưa chạy | |
| AC-P07-10 | REQ-P07-14 | TC-UNIT-CG-002, TC-GOLD-CG-001 | Chưa chạy | |
| AC-P07-11 | REQ-P07-15 | TC-INT-PIPE-019 | Chưa chạy | |
| AC-P07-12 | REQ-P07-16 | TC-UNIT-HSL-005 | Chưa chạy | |
| AC-P07-13 | REQ-P07-17 | TC-INT-PIPE-004, TC-GOLD-HSL-002, TC-GOLD-CG-002 | Chưa chạy | |
| AC-P07-14 | REQ-P07-18 | TC-PERF-HSL-001 | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-HSL-006 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Slider → frame p95 (A/B/C) | 16 / 33 / 60 ms | | | |
| N11+N12 @L2 · @L0 (B) | ≤ 0,6 · 4 ms | | | |
| `dev_color_sample` | ≤ 10 ms | | | |
| Parity MT-1 | mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | | | |

## 3. Golden/Ảnh
- Da DEC-037: w_Cam(48°) ___ ; ΔH/ΔC G3 ___
- Preset R40 (31 preset VN/CN) + người duyệt Imaging/Trend Curator: ___
- Spike S-P07-1: hằng chốt ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`edit.hsl.tat`, `edit.grading.wheel_*`, `link_preview`)  - [ ] tooltip  - [ ] guide `#hsl`, `#phoi-mau`  - [ ] bàn phím wheel (U03)

## 5. Hiến chương
- [ ] Điều 4.1–4.4, 7, 9, 10 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P07-01…06; CHG (T-P07-16).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Trend Curator: ___  PM: ___
