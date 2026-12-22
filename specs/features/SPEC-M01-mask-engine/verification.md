---
id: VER-M01
spec: SPEC-M01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M01 (Mask engine & điều chỉnh cục bộ)

> Skeleton. Ô `…` = chưa đo.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-M01-01 | 01, 16 | TC-UNIT-MASK-001, TC-INT-MASK-001 | Một phần (T-M01-01): TC-UNIT-MASK-001 xanh (radial dùng khóa `edge`, CHG-0031) | `crates/literaw-core/tests/mask_params.rs` |
| AC-M01-02 | 02 | TC-UNIT-MASK-002, TC-GOLD-MASK-001 | Một phần (T-M01-04): TC-UNIT-MASK-002 ✅ (orientation 6 + méo, L0–L2 ≤ 0,5 px L0; lệch trục ≤ 0,5 %); TC-GOLD-MASK-001 … | `cargo test -p literaw-core --test mask_analytic` |
| AC-M01-03 | 03, 04, 05 | TC-UNIT-MASK-003, TC-GOLD-MASK-002 | Một phần (T-M01-04): TC-UNIT-MASK-003 ✅ (proptest 5 000 bộ mỗi hình, ≤ 1e-6); TC-GOLD-MASK-002 … | `cargo test -p literaw-core --test mask_analytic` |
| AC-M01-04 | 06, 22 | TC-UNIT-MASK-004 | Một phần (T-M01-04): phần `luminance` ✅; preset zones (REQ-M01-22) … | `cargo test -p literaw-core --test mask_analytic` |
| AC-M01-05 | 07 | TC-UNIT-MASK-005, TC-GOLD-MASK-003 | Một phần (T-M01-04): TC-UNIT-MASK-005 ✅; TC-GOLD-MASK-003 … | `cargo test -p literaw-core --test mask_analytic` |
| AC-M01-06 | 08, 17 | TC-UNIT-MASK-006, TC-UNIT-MASK-007 | … | … |
| AC-M01-07 | 09 | TC-UNIT-MASK-008, TC-INT-MASK-002 | … | … |
| AC-M01-08 | 10 | TC-UNIT-MASK-009, TC-GOLD-MASK-004 | Một phần (T-M01-03): TC-UNIT-MASK-009 ✅ (proptest 10 000 bộ); TC-GOLD-MASK-004 … | `cargo test -p literaw-core --test mask_combine` |
| AC-M01-09 | 11, 12 | TC-UNIT-MASK-010, TC-GOLD-MASK-005 | Một phần (T-M01-03): TC-UNIT-MASK-010 ✅ (độ rộng 10–90 % trong ± 5 %; preview L1–L3 vs export thu nhỏ p99 ≤ 2/255 trên khung 3000 px); TC-GOLD-MASK-005 … | `cargo test -p literaw-core --test mask_combine` |
| AC-M01-10 | 13 | TC-INT-MASK-003 | … | … |
| AC-M01-11 | 14 | TC-GOLD-MASK-006, TC-INT-PIPE-007, TC-UNIT-MASK-011 | … | … |
| AC-M01-12 | 15 | TC-INT-MASK-004 | … | … |
| AC-M01-13 | 17, 18 | TC-UNIT-MASK-012, TC-INT-MASK-005 | TC-UNIT-MASK-012 ✅ (10 test xanh, T-M01-02); TC-INT-MASK-005 … | `cargo test -p literaw-core --test stroke_codec`; fuzz `stroke_decode` 600 s, 221 612 753 lần chạy, 0 panic |
| AC-M01-14 | 19 | TC-INT-MASK-006 | … | … |
| AC-M01-15 | 20 | TC-INT-MASK-007, TC-GOLD-MASK-007 | … | … |
| AC-M01-16 | 21 | TC-INT-MASK-008, TC-E2E-MASK-001 | … | … |
| AC-M01-17 | 23, 08 | TC-E2E-MASK-002, TC-PERF-MASK-001 | … | … |

## 2. Ngân sách
| Chỉ số | Mục tiêu (Tier B) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nét cọ / khung | ≤ 8 ms (p95 khung ≤ 18 ms, ≥ 55 FPS) | … | … | … |
| Kéo handle 8 mask | ≤ 33 ms | … | … | … |
| N14 8 mask đơn giản @L2 | ≤ 8 ms | … | … | … |
| N14 8 mask nặng @L2 | ≤ 20 ms | … | … | … |
| Feather pass | ≤ 10 ms | … | … | … |
| Export N14 / tile 1024² | ≤ 8 ms | … | … | … |
| Gộp nét 2 000 nét | ≤ 300 ms | … | … | … |
| VRAM mask (32 mask) | ≤ 128 MB | … | … | … |
| GPU vs CPU |Δα| | ≤ 1/1024 | … | dGPU/iGPU/WARP | … |
| Preview vs export α p99 | ≤ 2/255 | … | … | … |

## 3. Golden/Ảnh
- TC-GOLD-MASK-001…007: danh sách golden mới + người duyệt (Imaging Lead): …
- Ảnh before/after (G1/G2, có quyền sử dụng): …

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `edit.mask.*`  - [ ] tooltip ≤ 80  - [ ] guide `05-mask-chinh-cuc-bo#cong-thuc-mask`, `#gop-net`  - [ ] bàn phím/tương phản con trỏ cọ

## 5. Hiến chương
- [ ] 2 không phá hủy (gộp nét hoàn tác được)  - [ ] 3 ngân sách  - [ ] 4.2 CPU tham chiếu + parity  - [ ] 9 clean-room  - [ ] 10 test trước  - [ ] 11 a11y  - [ ] 12 codec không panic

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q12 → kết luận: …
- FTO guided filter (RISK-018): …

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Imaging Lead: ___
