---
id: VER-L02
spec: SPEC-L02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L02 (Nhập preset `.xmp`)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L02-01 | REQ-L02-01, REQ-L02-02 | TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001 | Chưa chạy | |
| AC-L02-02 | REQ-L02-03, REQ-L02-04 | TC-UNIT-XMP-002, TC-UNIT-XMP-003 | Chưa chạy | |
| AC-L02-03 | REQ-L02-05, REQ-L02-06 | TC-UNIT-PRESET-007, TC-UNIT-PRESET-008, TC-UNIT-XMP-004 | Chưa chạy | |
| AC-L02-04 | REQ-L02-07 | TC-UNIT-PRESET-009 | Chưa chạy | |
| AC-L02-05 | REQ-L02-08, REQ-L02-09 | TC-UNIT-PRESET-010, TC-UNIT-PRESET-011 | Chưa chạy | |
| AC-L02-06 | REQ-L02-10…13 | TC-UNIT-PRESET-012, TC-UNIT-XMP-005 | Chưa chạy | |
| AC-L02-07 | REQ-L02-14…16 | TC-INT-XMP-001, TC-UNIT-XMP-006 | Chưa chạy | |
| AC-L02-08 | REQ-L02-17 | TC-GOLD-XMP-001 | Chưa chạy (BLK-005) | |
| AC-L02-09 | REQ-L02-18 | TC-UNIT-XMP-007 | Chưa chạy | |
| AC-L02-10 | REQ-L02-19, 20, 21, 24 | TC-E2E-XMP-001, TC-INT-XMP-002 | Chưa chạy | |
| AC-L02-11 | REQ-L02-22 | TC-UNIT-PRESET-015, TC-E2E-XMP-002 | Chưa chạy (v1) | |
| AC-L02-12 | REQ-L02-23 | TC-PERF-XMP-001 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| 1 tệp ≤ 64 KiB | ≤ 20 ms p95 | | | |
| Lô 100 tệp | ≤ 3 s | | | |
| Coverage XMP-SET | mean ≥ 90 %, min ≥ 75 % | | | |
| ΔE00 vs tham chiếu | mean ≤ 3 | | | |
| Fuzz | 1 h sạch, RSS ≤ 64 MB | | | |

## 3. Golden
- `golden/xmp/` (có điều kiện license) — người duyệt Imaging: ___ · Legal: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] `preset.import.*` vi/en  - [ ] tooltip  - [ ] guide `#nhap-xmp`  - [ ] dialog bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 9 clean-room: Legal ký nhật ký nguồn  - [ ] Điều 12: fuzz sạch

## 6. Vấn đề tồn đọng & ngoại lệ
- BLK-005 / Q6: ___
- DEC đề xuất L-12 (không hỗ trợ bảng nhị phân), L-13 (Sharpness 1:1): ___

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Legal: ___  PM: ___
