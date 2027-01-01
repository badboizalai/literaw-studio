---
id: VER-L03
spec: SPEC-L03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L03 (Hiệu ứng N16)

CHG-0092 duyệt thiết kế. Trên main tại thời điểm duyệt, registry có N16 và params P02 đã có bốn nhóm, còn executor Develop đang chuyền thẳng ở N16. Bảng này chờ test triển khai, golden và đo GPU; trạng thái duyệt spec không xác nhận tính năng đã chạy.

## 1. Ma trận AC

| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L03-01 | REQ-L03-01, REQ-L03-02 | TC-UNIT-FX-001, TC-UNIT-FX-002 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: cả hai TC Pass trên CPU tham chiếu; chưa có đường executor nào gọi (T-L03-06) |
| AC-L03-02 | REQ-L03-03, 09, 10 | TC-UNIT-FX-003, TC-GOLD-FX-001 | Một phần | `crates/literaw-core/tests/n16_coords.rs`: TC-UNIT-FX-003 Pass (lưới, tile, khóa, dirty, `lens.ca`); chưa có mã sản phẩm nào gọi (T-L03-06); TC-GOLD-FX-001 Pass: `crates/literaw-testkit/tests/effects_golden.rs` (hình học và highlight, CPU tham chiếu; HDR sai gain tối đa 2,03e-6) và `crates/literaw-gpu/tests/n16_vignette.rs` (WGSL so CPU trên llvmpipe, sai tối đa 5,58e-7); shader chưa được executor gọi (T-L03-06), chưa đo GPU thật |
| AC-L03-03 | REQ-L03-04…07 | TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006, TC-GOLD-FX-002 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-004, TC-UNIT-FX-006 Pass trên CPU; `crates/literaw-gpu/tests/n16_grain.rs`: TC-UNIT-FX-005 Pass trên llvmpipe (hash trùng bit, lặp ba lần trùng bit, GPU so CPU ≤ 1 LSB 16-bit); TC-GOLD-FX-002 Pass. Chưa đối chiếu adapter phần cứng; chưa có đường executor nào gọi (T-L03-06) |
| AC-L03-04 | REQ-L03-08, 22 | TC-GOLD-FX-002 | Một phần | `crates/literaw-testkit/tests/effects_golden.rs`: Pass trên CPU cho toàn khung 45,44 MP theo [CHG-0101](../../changes/CHG-0101-l03-grain-footprint/proposal.md): σ preview L2 0,00%, σ export 50% −2,62%, phổ preview 0,00 dB mỗi dải. `crates/literaw-gpu/tests/n16_grain.rs`: WGSL trên llvmpipe qua N17 CPU, vùng nội ảnh 1024², Pass với σ 0,00% / −2,63%, phổ 0,00 dB. Chưa đo qua executor thật (T-L03-06) và GPU Tier B. |
| AC-L03-05 | REQ-L03-11, 24 | TC-GOLD-FX-003, TC-UNIT-FX-007 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-007 Pass trên CPU; TC-GOLD-FX-003 chờ T-L03-07 |
| AC-L03-06 | REQ-L03-12 | TC-UNIT-FX-008, TC-GOLD-FX-004 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-008 Pass trên CPU; TC-GOLD-FX-004 chờ T-L03-07 |
| AC-L03-07 | REQ-L03-13, 14 | TC-GOLD-FX-005, TC-E2E-FX-001 | Hoãn sau v1 | |
| AC-L03-08 | REQ-L03-15, 16, 18 | TC-UNIT-FX-009, TC-UNIT-FX-010, TC-GOLD-FX-006 | Hoãn sau v1 | |
| AC-L03-09 | REQ-L03-17 | TC-INT-FX-001 | Hoãn sau v1 | |
| AC-L03-10 | REQ-L03-19 | TC-GOLD-FX-007, TC-INT-FX-002 | Chưa chạy | |
| AC-L03-11 | REQ-L03-20 | TC-PERF-FX-001, TC-PERF-FX-002 | Chưa chạy | |
| AC-L03-12 | REQ-L03-21 | TC-UNIT-FX-011 | Pass | `effects_schema.rs`, `sidecar_load.rs`, `sidecar_snapshot.rs`, test trong `literaw-preset/src/rules.rs` (CHG-0096, CHG-0097) |
| AC-L03-13 | REQ-L03-23 | TC-E2E-FX-002, TC-UNIT-FX-012 | Chưa chạy | |

## 2. Ngân sách

| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Grain / vignette fit-screen | ≤ 2 / 1 ms | | | |
| Halation (pass + áp) | ≤ 4 ms | | | |
| Glow L0 24 MP | ≤ 12 ms | | | |
| N16 đủ bốn ở L0 24 MP | ≤ 20 ms | | | |
| Slider p95 (A/B/C) | ≤ 16/33/60 ms | | | |
| VRAM thêm | ≤ 64 MB | | | |
| GPU vs CPU (ΔE00) | mean ≤ 0,1, p95 ≤ 0,5 | | | |
| Tile vs full (ΔE00) | max ≤ 0,1 (cục bộ), p99 ≤ 0,3 (toàn cục) | | | |
| Preview vs export | SSIM ≥ 0,98; σ grain ±10 %, phổ ≤ 1,5 dB | | | |

## 3. Golden

- Dự kiến `testdata/golden/effects/manifest.json`, G1–G8 × 12 cấu hình v1, gồm fixture grain, crop, Orton HDR và halation đèn đêm. Kiểm ở T-L03-08; Imaging/Trend Curator ghi duyệt thẩm mỹ ở T-L03-12.

## 4. i18n / Tooltip / Guide / A11y

- [ ] Panel v1 có tool-leaf vi/en, tooltip 4 trường và guide `08-hieu-ung-anh-sang-film#hieu-ung`.
- [ ] T-L03-11 xác minh bàn phím, reset và NVDA trên đường app.

## 5. Hiến chương

- [ ] T-L03-08/12 cung cấp bằng chứng hiệu năng, màu và test-first; T-L03-11 cung cấp i18n, tooltip và a11y.

## 6. Vấn đề tồn đọng & ngoại lệ

- T-L03-01 đã xong theo CHG-0096/0097; quy tắc dirty/global N16 chỉ mới ghi trong hợp đồng, nối runtime ở T-L03-03/07.
- T-L03-02 mới có CPU tham chiếu (`nodes/effects/cpu_ref.rs`), nhận tọa độ V qua hàm của người gọi; chưa có mã sản phẩm nào gọi, nên N16 vẫn chuyền thẳng trong app.
- T-L03-03: `ViewCoordMap` và `first_dirty_with_effects` mới có test, app chưa gọi. Nút NaN trong lưới đánh dấu ô phải dùng bản đồ chính xác; T-L03-05/06 cần đổi NaN thành giá trị canh khi nạp GPU.
- T-L03-06/07 cần nối N16 vào preview/export và chứng minh prep nhận đầu ra N15 L3. Kết quả chất lượng, parity, thời gian trên Windows/GPU và duyệt thẩm mỹ Q1/Q3/Q7 chưa có.
- FR-114/115 và các AC tương ứng hoãn sau v1 theo CHG-0092.

## 7. Ký duyệt

QA: ___  Tech Lead: ___  Imaging Lead: ___  PM: ___
