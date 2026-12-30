---
id: VER-R05
spec: SPEC-R05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R05 (Liquify theo khuôn mặt)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R05-01 | REQ-R05-01, REQ-R05-26 | TC-UNIT-LIQ-001, TC-INT-LIQ-001 | Một phần: TC-UNIT-LIQ-001 Pass (T-R05-01); TC-INT-LIQ-001 chưa chạy. Kiểu tham số chưa được mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_params.rs` |
| AC-R05-02 | REQ-R05-02, REQ-R05-03 | TC-UNIT-LIQ-002 | Chưa chạy | |
| AC-R05-03 | REQ-R05-04 | TC-UNIT-LIQ-003, TC-GOLD-LIQ-001 | Chưa chạy | |
| AC-R05-04 | REQ-R05-05, REQ-R05-06 | TC-UNIT-LIQ-004, TC-UNIT-LIQ-005 | Chưa chạy | |
| AC-R05-05 | REQ-R05-07 | TC-UNIT-LIQ-006, TC-E2E-LIQ-001 | Chưa chạy | |
| AC-R05-06 | REQ-R05-08 | TC-UNIT-LIQ-007 | Chưa chạy | |
| AC-R05-07 | REQ-R05-09, REQ-R05-10 | TC-UNIT-LIQ-008, TC-INT-LIQ-002 | Chưa chạy | |
| AC-R05-08 | REQ-R05-11 | TC-INT-LIQ-003, TC-E2E-LIQ-002 | Chưa chạy | |
| AC-R05-09 | REQ-R05-12, REQ-R05-13, REQ-R05-14 | TC-UNIT-LIQ-009, TC-GOLD-LIQ-002 | Chưa chạy | |
| AC-R05-10 | REQ-R05-15 | TC-INT-LIQ-004 | Chưa chạy | |
| AC-R05-11 | REQ-R05-16, REQ-R05-17 | TC-E2E-LIQ-003, TC-UNIT-LIQ-010 | Chưa chạy | |
| AC-R05-12 | REQ-R05-18, REQ-R05-19 | TC-GOLD-LIQ-003, TC-UNIT-LIQ-011 | Chưa chạy | |
| AC-R05-13 | REQ-R05-20 | TC-INT-LIQ-005, TC-GOLD-LIQ-004 | Chưa chạy | |
| AC-R05-14 | REQ-R05-21 | TC-PERF-LIQ-001, TC-PERF-LIQ-002 | Chưa chạy | |
| AC-R05-15 | REQ-R05-22 | TC-E2E-LIQ-004 | Chưa chạy | |
| AC-R05-16 | REQ-R05-23 | TC-INT-LIQ-006 | Chưa chạy | |
| AC-R05-17 | REQ-R05-24 | TC-GOLD-LIQ-005, TC-E2E-LIQ-005 | Chưa chạy | |
| AC-R05-18 | REQ-R05-25 | TC-E2E-LIQ-006 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Giải MLS lưới 65²/mặt | ≤ 3 ms CPU Tier B | | | |
| Warp preview fit-screen | ≤ 4 ms Tier B | | | |
| Liquify tay dab → frame | ≤ 16,7 ms Tier B (≥ 60 FPS) | | | |
| Export 24MP phần R05 | ≤ 0,12 s Tier B | | | |
| Phát hiện đoạn thẳng | ≤ 40 ms/ảnh | | | |
| VRAM đỉnh R05 @61MP | ≤ 64 MB | | | |
| Trần tuyệt đối (9 slider) | ± 5 % tương đối | | | |
| id_drift sau giới hạn | ≤ 0,05 | | | |
| Độ cong đường nền (protect_lines) | ≤ 1 px | | | |
| Bias Monk (% đổi bộ phận, tỉ lệ limited) | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/` và bộ golden `liquify` (50 mặt, SYN-LINES, G3 level 3) — người duyệt: ___
- Báo cáo spike T-R05-02 (similarity vs rigid vs TPS, lưới, ε): ___
- Báo cáo đánh giá ngưỡng nhận diện T-R05-04 (`id_drift`): ___
- Báo cáo bias Monk T-R05-10 (`docs/08-qa/reports/monk-r05.md`): ___
- Báo cáo BAP T-R05-11 (`docs/08-qa/reports/bap-r05.md`, tự nhiên, nhận ra người, theo nhóm Monk): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (khớp `locale.schema.json` F05)  - [ ] tooltip (thang mới Q6)  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#liquify-mat` (9 slider v1)  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Đã duyệt Gate S1/S2 tại [CHG-0089](../../changes/CHG-0089-approve-face-liquify/proposal.md) (Q1–Q12 đã đóng).
- Bằng chứng còn chờ trước khi bật cờ phát hành `retouch_liquify_v1`:
  1. **FTO RISK-018 (DEC-082):** xác nhận bằng văn bản của Legal cho MLS (Schaefer 2006) và Hough xác suất.
  2. **Spike T-R05-02 & đo hiệu năng Windows/GPU (T-R05-07):** xác minh cấu hình lưới 65² / Similarity / ε và ngân sách §5 theo tier thật.
  3. **BLK-002 / Monk / BAP (T-R05-04, T-R05-10, T-R05-11):** đủ ≥ 30 mặt hợp lệ có model release cho mỗi nhóm Monk và đạt gate công bằng + BAP "tự nhiên"/"nhận ra người".
  4. **Đợt đồng bộ tài liệu sau:** cập nhật `specs/README.md`, `06_CONSISTENCY_DECISIONS.md` và mô tả BR-012 (chuyển mẫu số `disp_max_pct` theo IOD — DEC-080).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
