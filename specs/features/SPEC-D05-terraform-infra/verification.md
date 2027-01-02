---
id: VER-D05
spec: SPEC-D05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D05

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D05-01 | REQ-D05-01, -02 | TC-INT-INFRA-001 | Chưa chạy | T-D05-01: đã viết `infra/envs/bootstrap/tests/bootstrap.tftest.hcl`; phiên agent không được phép chạy `terraform`; 3 root env thuộc T-D05-07 |
| AC-D05-02 | REQ-D05-03 | TC-INT-INFRA-002 | Một phần | T-D05-06: test đổi biến domain kiểm các hostname trên fixture; chưa chạy với root staging thật |
| AC-D05-03 | REQ-D05-04, -05 | TC-INT-INFRA-003 | Một phần | T-D05-06: `infra/tests/test_plan_assert.py` đạt trên fixture tổng hợp (26 test qua unittest và pytest); chưa chạy với plan staging thật |
| AC-D05-04 | REQ-D05-06, -07 | TC-INT-INFRA-003, TC-INT-INFRA-004 | Một phần | T-D05-06: cùng tệp test đạt cho binding, route, logs, rate limit, secret; chưa có plan thật |
| AC-D05-05 | REQ-D05-08 | TC-INT-INFRA-005 | Chưa chạy | |
| AC-D05-06 | REQ-D05-09 | TC-INT-INFRA-006 | Một phần | T-D05-05: `terraform test` đạt 2/2 bằng mock plan với provider 0.14.13, kiểm project, key, DSN nhạy cảm, vùng mặc định và từ chối vùng sai. T-D05-06: fixture kiểm cả hai alert. Điều kiện alert thực và checklist scrub còn mở (xem `infra/RUNBOOK.md`) |
| AC-D05-07 | REQ-D05-10 | TC-INT-INFRA-007 | Chưa chạy | |
| AC-D05-08 | REQ-D05-11, -12 | TC-INT-INFRA-008 | Một phần | T-D05-06: cùng tệp test đạt cho chặn destroy/replace prod; `prevent_destroy` không có trong JSON plan, kiểm ở T-D05-03/07; job CI thuộc T-D05-08 |
| AC-D05-09 | REQ-D05-13 | TC-INT-INFRA-009 | Chưa chạy | |
| AC-D05-10 | REQ-D05-14 | TC-INT-INFRA-010 | Chưa chạy | |
| AC-D05-11 | REQ-D05-15, -16 | TC-INT-INFRA-004, TC-INT-INFRA-011 | Một phần | T-D05-06: fixture kiểm phát hiện giá trị giống secret; kiểm chứng state, log và quyền token thật còn mở |
| AC-D05-12 | REQ-D05-17, -18 | TC-INT-INFRA-012 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-INT-INFRA-001…012, TC-PERF-INFRA-001…002 (tiền tố mới `INFRA`; RTM hiện không có FR riêng cho hạ tầng — truy vết qua FR-184, FR-188, FR-193).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Job infra-static | ≤ 3 phút | | ubuntu-latest | |
| Job plan 2 env | ≤ 5 phút | | ubuntu-latest | |
| Chi phí prod/tháng | ≤ 35 USD | | hóa đơn | |
| RTO Worker / D1 | ≤ 15 / ≤ 60 phút | | staging | |

## 3. Golden/Ảnh
- Không áp dụng. Thủ công: xác nhận scrub IP Sentry trong UI (ảnh chụp màn hình cấu hình, không chứa dữ liệu thật) — người kiểm: QA/Release.

## 4. i18n / Tooltip / Guide / A11y
- Không áp dụng (không UI). [ ] `infra/README.md`, `infra/RUNBOOK.md` tiếng Việt đầy đủ lệnh.

## 5. Hiến chương
- [ ] Điều 1.1–1.4, 8 (cổng spec §10), 10, 12.3, 13 đạt; gitleaks sạch trên plan/log/state.

## 6. Vấn đề tồn đọng & ngoại lệ
- Các quyết định kỹ thuật tại spec §9; các cổng pháp lý và tài khoản tại §10.

## 7. Ký duyệt
QA/Release: ___  Tech Lead: ___  Legal: ___
