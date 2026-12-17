---
id: VER-P08
spec: SPEC-P08
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P08

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P08-01 | REQ-P08-01, -02 | TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001 | Chưa chạy | |
| AC-P08-02 | REQ-P08-03, -14 | TC-UNIT-PRF-002 | Chưa chạy | |
| AC-P08-03 | REQ-P08-04, -05 | TC-UNIT-PRESET-018, TC-UNIT-PRF-003 | Chưa chạy | |
| AC-P08-04 | REQ-P08-06, -07 | TC-UNIT-PRF-004 | Chưa chạy | |
| AC-P08-05 | REQ-P08-08 | TC-UNIT-PRF-005 | Chưa chạy | |
| AC-P08-06 | REQ-P08-09 | TC-UNIT-PRF-006 | Chưa chạy | |
| AC-P08-07 | REQ-P08-10 | TC-GOLD-PRF-001 | Chưa chạy | |
| AC-P08-08 | REQ-P08-11, -12 | TC-INT-PRF-001 | Chưa chạy | |
| AC-P08-09 | REQ-P08-13 | TC-INT-PRF-002 | Chưa chạy | |
| AC-P08-10 | REQ-P08-15, -16 | TC-INT-PIPE-006, TC-INT-PIPE-019, TC-GOLD-PRF-002 | Chưa chạy | |
| AC-P08-11 | REQ-P08-17 | TC-PERF-PRF-001 | Chưa chạy | |
| AC-P08-12 | REQ-P08-30 | TC-GOLD-PRF-001 (mở rộng `color_stack`), TC-UNIT-PIPE (cache key N13) | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-PRF-007 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N13 LUT 33³ @L0 24MP (A/B/C) | 4 / 10 / 40 ms | | | |
| N13 @L2 | 0,4 / 1 / 4 ms | | | |
| Kéo Amount → frame p95 | 16 / 33 / 60 ms | | | |
| Nhập 65³ · upload | ≤ 200 ms · ≤ 20 ms | | | |
| Parity | ≤ 1e-5/kênh; MT-1 mean ≤ 0,1 · p95 ≤ 0,5 | | | |
| Fuzz 1 h | 0 crash / OOM | | | |

## 3. Golden/Ảnh
- TC-GOLD-PRF-001 (G3 × SYN-LOOK, Δh ≤ 8° @60) + TC-GOLD-PRF-002 (G7 LUT-SET) — người duyệt Imaging: ___
- Spike S-P08-1 (resample 129→65): ΔE = ___ ; quyết định Q-P08-01: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.profile.*` mới, `common.error.lut_invalid/hald_invalid`  - [ ] tooltip  - [ ] guide `05-look-va-lut`  - [ ] danh sách LUT điều hướng bàn phím

## 5. Hiến chương
- [ ] Điều 2.3, 4.1–4.4, 8.1 (asset), 9 (clean-room), 12.1 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P08-01…08; CHG (T-P08-15).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
