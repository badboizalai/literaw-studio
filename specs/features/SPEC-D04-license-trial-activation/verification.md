---
id: VER-D04
spec: SPEC-D04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D04

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D04-01 | REQ-D04-01, -02 | TC-UNIT-LIC-001, TC-UNIT-LIC-002 | Đạt (khóa test) | `crates/literaw-license/tests/vectors.rs`: RFC 8032 TEST 1–3, V1 trả đúng `Claims`, V2 `wrong_major`. Khóa thật `k1`/`k2` chưa có: bản release chưa nhận license nào cho tới buổi ký khóa (plan §5). |
| AC-D04-02 | REQ-D04-02, -03 | TC-UNIT-LIC-003, TC-UNIT-LIC-004 | Một phần | `crates/literaw-license/tests/tamper.rs` (10 000 ca lật bit, V3, V6–V9) và test trong `src/jcs.rs` đạt. Phần "giữ nguyên trạng thái trước đó" chờ T-D04-04 và T-D04-06, `revoked` chờ T-D04-05. |
| AC-D04-03 | REQ-D04-04 | TC-UNIT-LIC-005 | Một phần | `crates/literaw-license/tests/schema.rs`: đúng 8 trường, `verify` khớp schema, quét PII đạt. Phần `license-issuer` từ chối `--name`/`--email` chờ T-D04-03. |
| AC-D04-04 | REQ-D04-05, -06 | TC-UNIT-LIC-006, TC-INT-LIC-001 | Chưa chạy | |
| AC-D04-05 | REQ-D04-07, -08 | TC-UNIT-LIC-007, TC-INT-LIC-002 | Chưa chạy | |
| AC-D04-06 | REQ-D04-09 | TC-INT-LIC-003, TC-PERF-LIC-001 | Chưa chạy | |
| AC-D04-07 | REQ-D04-10, -11, -16 | TC-INT-LIC-004, TC-UNIT-LIC-008 | Một phần | `crates/literaw-license/tests/activation.rs` (khóa test): vector V4 `machine_hash` 26 ký tự, khác nhau giữa 2 `lid`; token sai chữ ký, khóa, `lid` hoặc `mh` bị từ chối. Body request, lưu token và thời gian ≤ 5 s chờ T-D04-06 và T-D04-07. |
| AC-D04-08 | REQ-D04-12, -13 | TC-INT-LIC-005 | Chưa chạy | |
| AC-D04-09 | REQ-D04-14 | TC-INT-LIC-006, TC-UNIT-LIC-009 | Một phần | `crates/literaw-license/tests/activation.rs`: LRQ1 đúng 88 ký tự, round-trip đủ 130 bit `machine_hash`, đổi một ký tự bất kỳ bị từ chối; codec `LRA1` round-trip. `offline-respond` chờ T-D04-03; lưu token và 0 kết nối chờ T-D04-06. |
| AC-D04-10 | REQ-D04-15, -19 | TC-INT-LIC-007 | Chưa chạy | |
| AC-D04-11 | REQ-D04-17, -18 | TC-INT-LIC-008, TC-UNIT-LIC-010 | Một phần | `crates/literaw-license/tests/crl.rs`: CRL ký đúng chứa `lid`; chữ ký sai, khóa kích hoạt, sai schema bị từ chối. Lịch tải, Air-gapped và trạng thái `revoked` chờ T-D04-04 và T-D04-07. |
| AC-D04-12 | REQ-D04-20 | TC-INT-LIC-009 | Chưa chạy | |
| AC-D04-13 | REQ-D04-21, -22 | TC-INT-LIC-010, TC-UNIT-LIC-011 | Chưa chạy | TC-INT-LIC-010: `tools/tests/scan-artifacts.test.sh`, chạy trong job CI `secrets` (chưa có kết quả). TC-UNIT-LIC-011 thuộc task khác. |
| AC-D04-14 | REQ-D04-23 | TC-E2E-LIC-001 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-LIC-001…011, TC-INT-LIC-001…010, TC-E2E-LIC-001, TC-PERF-LIC-001…002 (khớp tiền tố RTM `TC-INT-LIC-*`, `TC-E2E-LIC-*`). TC-INT-UPD-009 theo DEC-140: dùng offline vô thời hạn, không grace.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| verify license + token p99 | ≤ 1 ms | | Tier C | |
| Thêm vào khởi động | ≤ 5 ms | | Tier B | |
| Kích hoạt online p95 | ≤ 5 s | | staging | |
| Worker xử lý p95 | ≤ 150 ms | | wrangler dev | |
| RAM thêm | ≤ 1 MB | | Tier B | |
| Kết nối mạng khi offline | 0 | | Win CI | |

## 3. Golden/Ảnh
- Không có golden màu. Kiểm thủ công: ảnh xuất khi hết dùng thử có watermark đúng góc/kích thước (QA chụp 3 tỉ lệ khung).
- Security checklist (08-qa, IMP-QA-008): sửa 1 byte `license.lic`, ghép chữ ký license khác, token máy khác, CRL giả — người kiểm: QA.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `common.license.*`, `common.error.license_reason.*`  - [ ] tooltip 4 tool-leaf `common.settings.license.*`  - [ ] guide `12-cau-hoi-thuong-gap#kich-hoat-giay-phep`, `#kich-hoat-offline`, `#doi-may`, `#het-han-dung-thu`  - [ ] bàn phím/focus trap, nút Sao chép mã

## 5. Hiến chương
- [ ] Điều 1.1–1.4, 2, 3, 8, 10, 12.1, 12.3 đạt; không khóa riêng trong repo/CI/Worker (gitleaks sạch)

## 6. Vấn đề tồn đọng & ngoại lệ
- Xem các quyết định tại spec §9 và cổng trước phát hành tại §10. Hợp đồng LRQ1 theo CHG-0114, plan §2.5.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Legal: ___
