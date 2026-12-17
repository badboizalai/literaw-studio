---
id: VER-L03
spec: SPEC-L03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L03 (Hiệu ứng N16)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L03-01 | REQ-L03-01, REQ-L03-02 | TC-UNIT-FX-001, TC-UNIT-FX-002 | Chưa chạy | |
| AC-L03-02 | REQ-L03-03, 09, 10 | TC-UNIT-FX-003, TC-GOLD-FX-001 | Chưa chạy | |
| AC-L03-03 | REQ-L03-04…07 | TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006 | Chưa chạy | |
| AC-L03-04 | REQ-L03-08, 22 | TC-GOLD-FX-002 | Chưa chạy | |
| AC-L03-05 | REQ-L03-11, 24 | TC-GOLD-FX-003, TC-UNIT-FX-007 | Chưa chạy | |
| AC-L03-06 | REQ-L03-12 | TC-UNIT-FX-008, TC-GOLD-FX-004 | Chưa chạy | |
| AC-L03-07 | REQ-L03-13, 14 | TC-GOLD-FX-005, TC-E2E-FX-001 | Chưa chạy | |
| AC-L03-08 | REQ-L03-15, 16, 18 | TC-UNIT-FX-009, TC-UNIT-FX-010, TC-GOLD-FX-006 | Chưa chạy | |
| AC-L03-09 | REQ-L03-17 | TC-INT-FX-001 | Chưa chạy | |
| AC-L03-10 | REQ-L03-19 | TC-GOLD-FX-007, TC-INT-FX-002 | Chưa chạy | |
| AC-L03-11 | REQ-L03-20 | TC-PERF-FX-001, TC-PERF-FX-002 | Chưa chạy | |
| AC-L03-12 | REQ-L03-21 | TC-UNIT-FX-011 | Chưa chạy | |
| AC-L03-13 | REQ-L03-23 | TC-E2E-FX-002, TC-UNIT-FX-012 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Grain / vignette / leak fit-screen | ≤ 2 / 1 / 1,5 ms | | | |
| Halation / rays | ≤ 4 / 4 ms | | | |
| Glow L0 24MP | ≤ 12 ms | | | |
| N16 đủ 6 | ≤ 20 ms | | | |
| Slider p95 | 16/33/60 ms | | | |
| VRAM thêm | ≤ 64 MB | | | |
| GPU vs CPU | mean ≤ 0,1, p95 ≤ 0,5 | | | |
| σ grain preview vs export | ±10 % | | | |

## 3. Golden
- `golden/effects/` (G1–G8 × 12 cấu hình; 12 texture leak) — người duyệt Imaging: ___ · Trend Curator: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] `effects.*` vi/en  - [ ] tooltip 4 trường  - [ ] guide `08-hieu-ung-anh-sang-film`  - [ ] tay nắm bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 3, 4, 8, 9, 10, 11, 12

## 6. Vấn đề tồn đọng & ngoại lệ
- CHG đề xuất P02 (`contracts/schema-extension.md`): ___
- DEC đề xuất L-7 (khung tọa độ), L-8 (seed grain), L-9 (pass toàn cục), L-10 (texture thủ tục), L-11 (schema): ___
- Hằng [ƯỚC LƯỢNG] (Q1): ___

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging Lead: ___  PM: ___
