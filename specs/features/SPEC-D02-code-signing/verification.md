---
id: VER-D02
spec: SPEC-D02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D02

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D02-01 | REQ-D02-01, REQ-D02-02, REQ-D02-06 | TC-INT-SIGN-001, TC-INT-SIGN-002 | Chưa chạy | |
| AC-D02-02 | REQ-D02-03, REQ-D02-04 | TC-INT-SIGN-003 | Chưa chạy | |
| AC-D02-03 | REQ-D02-05 | TC-UNIT-SIGN-001 | Chưa chạy | |
| AC-D02-04 | REQ-D02-07, REQ-D02-08 | TC-INT-SIGN-004 | Chưa chạy | |
| AC-D02-05 | REQ-D02-07, REQ-D02-14 | TC-INT-SIGN-004 | Chưa chạy | |
| AC-D02-06 | REQ-D02-09 | TC-INT-SIGN-005 | Chưa chạy | |
| AC-D02-07 | REQ-D02-10 | TC-INT-SIGN-006 | Chưa chạy | Kiểm chặn publish mọi kênh với `none` và chặn build `UNSIGNED` tới updater hoặc tester. |
| AC-D02-08 | REQ-D02-11 | TC-INT-SIGN-007 | Chưa chạy | |
| AC-D02-09 | REQ-D02-12 | TC-UNIT-SIGN-002 | Chưa chạy | |
| AC-D02-10 | REQ-D02-13 | TC-E2E-SIGN-001 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SIGN-001…002, TC-INT-SIGN-001…007, TC-E2E-SIGN-001.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Thời gian ký thêm vào build | ≤ 5 phút | | CI | |
| Job verify-signatures | ≤ 6 phút | | CI | |
| PE "ours" có chữ ký + timestamp | 100 % | | CI | |
| Secret ký dài hạn | 0 | | review | |
| SmartScreen (RC) | ghi nhận | | VM Win11 | |
| Defender / Kaspersky / BKAV / Avast | không chặn | | VM Win11 | |

## 3. Golden/Ảnh
- Không áp dụng. Ảnh chụp: Properties → Digital Signatures của setup.exe; màn hình SmartScreen (nếu có).

## 4. i18n / Tooltip / Guide / A11y
- [ ] tooltip: không áp dụng  - [ ] guide `12-cau-hoi-thuong-gap#smartscreen` vi/en  - [ ] A11y: không áp dụng

## 5. Hiến chương
- [ ] Điều 8.1, 12.3, 13.3 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike `signCommand` (T-D02-01): _chưa chạy_.
- Các quyết định tại spec §9; cổng ký và phát hành tại §10. Kiểm chữ ký trước mọi phân phối ngoài nhóm phát triển, kể cả beta kín.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
