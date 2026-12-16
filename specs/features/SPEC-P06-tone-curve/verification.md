---
id: VER-P06
spec: SPEC-P06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P06

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P06-01 | REQ-P06-01, -02 | TC-UNIT-CRV-001 | Chưa chạy | |
| AC-P06-02 | REQ-P06-03 | TC-UNIT-CURVE-001, -002, -003, -004 | Chưa chạy | |
| AC-P06-03 | REQ-P06-04 | TC-UNIT-CURVE-005, TC-UNIT-CRV-002 | Chưa chạy | |
| AC-P06-04 | REQ-P06-05 | TC-UNIT-CRV-003 | Chưa chạy | |
| AC-P06-05 | REQ-P06-06, -08 | TC-UNIT-CRV-004, TC-GOLD-CRV-001 | Chưa chạy | |
| AC-P06-06 | REQ-P06-07 | TC-UNIT-CURVE-006 | Chưa chạy | |
| AC-P06-07 | REQ-P06-09 | TC-UNIT-CURVE-007, TC-GOLD-CRV-002 | Chưa chạy | |
| AC-P06-08 | REQ-P06-10 | TC-INT-CRV-001 | Chưa chạy | |
| AC-P06-09 | REQ-P06-11 | TC-UNIT-CRV-005 | Chưa chạy | |
| AC-P06-10 | REQ-P06-12 | TC-UNIT-CRV-006, TC-PERF-CRV-001 | Chưa chạy | |
| AC-P06-11 | REQ-P06-13, -14 | TC-INT-PIPE-004, TC-INT-PIPE-019, TC-GOLD-CRV-003 | Chưa chạy | |
| AC-P06-12 | REQ-P06-15 | TC-PERF-CRV-002 | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-CRV-007 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kéo điểm → frame p95 (A/B/C) | 16 / 33 / 60 ms | | | |
| Bake 3 LUT | ≤ 0,2 ms | | | |
| N09 Mega-Pass @L2 · @L0 (B) | ≤ 0,3 · 2 ms | | | |
| `curve_sample` | ≤ 1 ms | | | |
| Parity MT-1 | mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | | | |

## 3. Golden/Ảnh
- Golden mới (TC-GOLD-CRV-001…003) + người duyệt Imaging: ___
- Spike S-P06-1: λ = ___, b = ___ ; người duyệt: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`edit.curve.param_*`, `monotone_lock`, `reset_channel`)  - [ ] tooltip  - [ ] guide `#duong-cong`  - [ ] bàn phím/tương phản (U03)

## 5. Hiến chương
- [ ] Điều 4.1–4.4, 9 (clean-room), 10 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P06-01…06; CHG (T-P06-15).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___
