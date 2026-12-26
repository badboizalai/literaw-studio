---
id: VER-R02
spec: SPEC-R02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R02 (Khuyết điểm và quầng thâm)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R02-01 | REQ-R02-01, REQ-R02-02, REQ-R02-03 | TC-UNIT-BLM-001, TC-UNIT-BLM-002 | Chưa chạy | |
| AC-R02-02 | REQ-R02-04, REQ-R02-05 | TC-UNIT-BLM-003 | Chưa chạy | |
| AC-R02-03 | REQ-R02-06 | TC-INT-BLM-001 | Hoãn sau v1 | |
| AC-R02-04 | REQ-R02-07, REQ-R02-08, REQ-R02-22 | TC-INT-BLM-002, TC-E2E-BLM-001 | Chưa chạy | |
| AC-R02-05 | REQ-R02-09, REQ-R02-10, REQ-R02-11, REQ-R02-18 | TC-GOLD-BLM-001, TC-UNIT-BLM-004 | Chưa chạy | |
| AC-R02-06 | REQ-R02-12, REQ-R02-15 | TC-INT-BLM-003, TC-GOLD-BLM-002 | Chưa chạy | |
| AC-R02-07 | REQ-R02-13 | TC-UNIT-SKIN-040, TC-GOLD-SKIN-040 | Hoãn sau v1 | |
| AC-R02-08 | REQ-R02-14 | TC-GOLD-SKIN-041, TC-UNIT-SKIN-041 | Chưa chạy | |
| AC-R02-09 | REQ-R02-16 | TC-GOLD-BLM-003 | Chưa chạy | |
| AC-R02-10 | REQ-R02-17 | TC-GOLD-BLM-004 | Chưa chạy | |
| AC-R02-11 | REQ-R02-19, REQ-R02-20 | TC-INT-BLM-004 | Chưa chạy | |
| AC-R02-12 | REQ-R02-21 | TC-PERF-BLM-001, TC-PERF-BLM-002 | Chưa chạy | |
| AC-R02-13 | REQ-R02-23 | TC-INT-BLM-005 | Chưa chạy | |
| AC-R02-14 | REQ-R02-24 | TC-E2E-BLM-002 | Chưa chạy | |
| AC-R02-15 | REQ-R02-25 | TC-INT-BLM-006 | Chưa chạy | |
| (contract) | schema/params | TC-UNIT-BLM-005 | Đạt (7 test) | `cargo test -p literaw-retouch --test blemish_params`; `cargo run -p gen-contracts` không đổi thêm |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Dò 1 mặt 24MP | ≤ 400 ms Tier B / ≤ 1,2 s CPU | | | |
| Heal 50 điểm preview | ≤ 300 ms Tier B | | | |
| Bật/tắt điểm → frame | ≤ 33 ms Tier B | | | |
| Recall / precision heuristic | ≥ 0,75 / ≥ 0,80 | | | |
| Nốt ruồi bị tự chọn | ≤ 2 % | | | |
| Bias Monk recall/precision | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới `golden/blemish/` — người duyệt: ___ · Báo cáo spike nhãn sớm (T-R02-02): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `06-retouch-da#xoa-vat-the`  - [ ] bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q9 đã đóng (spec §9, CHG-0077). Còn chờ bằng chứng: engine heal M06 và FTO, bộ nhãn BLK-002, BAP, ngân sách Tier A/B/C.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
