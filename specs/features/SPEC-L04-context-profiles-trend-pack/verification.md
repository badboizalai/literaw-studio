---
id: VER-L04
spec: SPEC-L04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L04 (Context Profiles + trend pack)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L04-01 | REQ-L04-01, 02, 03 | TC-UNIT-CTX-001, TC-UNIT-CTX-002 | Chưa chạy | |
| AC-L04-02 | REQ-L04-04, 05, 06 | TC-INT-CTX-001, TC-INT-CTX-002 | Chưa chạy | |
| AC-L04-03 | REQ-L04-07, 08, 09 | TC-INT-CTX-003 | Chưa chạy | |
| AC-L04-04 | REQ-L04-10, 23 | TC-UNIT-CTX-003, TC-UNIT-CTX-004 | Chưa chạy | |
| AC-L04-05 | REQ-L04-11 | TC-INT-CTX-004 | Chưa chạy | |
| AC-L04-06 | REQ-L04-12, 13 | TC-E2E-CTX-001 | Chưa chạy | |
| AC-L04-07 | REQ-L04-14, 15 | TC-UNIT-CTX-005, TC-INT-CTX-005 | Chưa chạy | |
| AC-L04-08 | REQ-L04-16, 17 | TC-UNIT-TRD-001 | Chưa chạy | |
| AC-L04-09 | REQ-L04-18 | TC-GOLD-TRD-001 | Chưa chạy | |
| AC-L04-10 | REQ-L04-19 | TC-E2E-TRD-001 | Chưa chạy (BLK-002) | |
| AC-L04-11 | REQ-L04-20, 21 | TC-UNIT-CTX-006, TC-E2E-CTX-002 | Chưa chạy | |
| AC-L04-12 | REQ-L04-22, 05 | TC-E2E-CTX-003 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nạp 15 profile | ≤ 10 ms | | | |
| Đổi ngữ cảnh → thứ tự preset | ≤ 100 ms p95 | | | |
| Gợi ý | ≤ 50 ms | | | |
| Cổng máy / preset | ≤ 5 phút CI | | | |
| Người mới mở → xuất | ≤ 3 phút trung vị | | | |

## 3. Trend pack
| Chỉ số | Mục tiêu | Thực tế |
|---|---|---|
| Ứng viên | 40 | |
| Qua cổng máy | — | |
| Qua BAP rút gọn | ≥ 30 | |
| Đổi tên theo DEC-076/9.3 | 100 % | |

## 4. i18n / Tooltip / Guide / A11y
- [ ] `context.*`, `preset.builtin.*`, `preset.suggest.*` vi/en  - [ ] quét từ cấm  - [ ] guide `09-preset-va-ngu-canh#ngu-canh`  - [ ] bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 1, 2, 5, 6, 7, 8, 9.3, 11, 12

## 6. Vấn đề tồn đọng & ngoại lệ
- Ngoại lệ BR vs dữ liệu (graduation/aodai level 1; prewedding Q3): ___
- CHG đề xuất P13 (`meta.context_id`), R02/R03 (`male → mens`), R06 (level, `auto_skin_tone`, `intentional_cast`): ___
- DEC đề xuất L-14…L-19: ___

## 7. Ký duyệt
QA: ___  Trend Curator: ___  UX: ___  Tech Lead: ___  PM: ___
