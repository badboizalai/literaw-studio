---
id: VER-D03
spec: SPEC-D03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D03

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D03-01 | REQ-D03-01, REQ-D03-05 | TC-INT-UPD-001, TC-UNIT-UPD-004 | Chưa chạy | |
| AC-D03-02 | REQ-D03-02 | TC-INT-UPD-007 | Chưa chạy | |
| AC-D03-03 | REQ-D03-03, REQ-D03-04, REQ-D03-20 | TC-UNIT-UPD-005, TC-UNIT-UPD-008 | Chưa chạy | |
| AC-D03-04 | REQ-D03-06, REQ-D03-07 | TC-INT-UPD-005, TC-UNIT-UPD-001 | Chưa chạy | |
| AC-D03-05 | REQ-D03-08 | TC-INT-UPD-003 | Chưa chạy | |
| AC-D03-06 | REQ-D03-09, REQ-D03-10 | TC-INT-UPD-002, TC-UNIT-UPD-002, TC-UNIT-UPD-006 | Chưa chạy | |
| AC-D03-07 | REQ-D03-11 | TC-INT-UPD-004 | Chưa chạy | |
| AC-D03-08 | REQ-D03-12, REQ-D03-13 | TC-INT-UPD-011, TC-E2E-UPD-001 | Chưa chạy | |
| AC-D03-09 | REQ-D03-13, REQ-D03-14, REQ-D03-15 | TC-E2E-UPD-001, TC-E2E-UPD-002 | Chưa chạy | |
| AC-D03-10 | REQ-D03-16 | TC-UNIT-UPD-001, TC-INT-UPD-006 | Chưa chạy | |
| AC-D03-11 | REQ-D03-17 | TC-E2E-UPD-003 | Chưa chạy | |
| AC-D03-12 | REQ-D03-18 | TC-INT-UPD-012 | Chưa chạy | |
| AC-D03-13 | REQ-D03-19, REQ-D03-22 | TC-UNIT-UPD-007, TC-INT-UPD-013 | Chưa chạy | |
| AC-D03-14 | REQ-D03-21, REQ-D03-23 | TC-INT-UPD-014 | Chưa chạy | |
| AC-D03-15 | REQ-D03-24 | TC-INT-UPD-015 | Chưa chạy | |

**TC dùng lại từ `docs/08-qa`:** TC-UNIT-UPD-001…002, TC-INT-UPD-001…007, TC-INT-UPD-011. **TC mới đề xuất bổ sung:** TC-UNIT-UPD-004…008, TC-INT-UPD-012…015, TC-E2E-UPD-001…003 (TC-E2E-015 trong `05_E2E_UAT_PLAN` ánh xạ sang TC-E2E-UPD-001).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Yêu cầu trước 30 s / chênh khởi động | 0 / ≤ 3 % | | Tier B | |
| Main thread khi kiểm tra | ≤ 2 ms | | CI | |
| RAM thêm khi tải | ≤ 16 MB | | CI | |
| Kill switch hiệu lực | ≤ 5 phút | | staging | |
| E2E N-1 → N | ≤ 3 phút | | CI | |
| Định danh trong request | 0 | | CI | |

## 3. Golden/Ảnh
- Không áp dụng. Ảnh chụp: thông báo cập nhật, dialog "Có gì mới", rollback (vi/en).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `common.update.*` (gồm `unsigned_warning`), `common.settings.section.updates`  - [ ] tooltip 4 control `common.settings.update_*`  - [ ] guide `12-cau-hoi-thuong-gap#cap-nhat`, `#kenh-beta`, `#quay-lai-phien-ban` (vi/en)  - [ ] `role="status"`, focus trap, Esc, lazy-load ≤ 250 KB gzip entry

## 5. Hiến chương
- [ ] Điều 1.2, 1.4, 2.3, 3.4, 5.1, 10, 12.3 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q-D03-01…06 đã đóng và phê duyệt thiết kế qua CHG-0108 (Q-19 đã chốt tại Gate G0).
- Kết quả spike plugin updater (T-D03-01): _chưa chạy_.
- Cổng pháp lý trước Beta/GA: xác nhận văn bản của Legal cho header `X-Install-Bucket` theo Luật 91/2025/QH15 (BLK-011; phương án dự phòng: ngừng gửi header, Worker mặc định bucket 99).
- Cổng vận hành trước phát hành công khai: tên miền/publisher (BLK-003), ký Authenticode (SPEC-D02 / BLK-004), hạ tầng Worker/R2/KV (SPEC-D05), khoá minisign production + biên bản khôi phục (T-D03-14).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
