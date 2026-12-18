---
id: VER-P04
spec: SPEC-P04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P04

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-P04-01 | REQ-P04-02, -03 | TC-UNIT-COLOR-004, -005, -006 | Đạt (`cargo test -p literaw-color`, T-P04-01) | PR #18; `crates/literaw-color/src/{primaries,cat}.rs` |
| AC-P04-02 | REQ-P04-04, -05 | TC-UNIT-COLOR-015, -016 | Chưa chạy | |
| AC-P04-03 | REQ-P04-06, -07 | TC-UNIT-COLOR-017 | Chưa chạy | |
| AC-P04-04 | REQ-P04-08 | TC-UNIT-COLOR-018 | Chưa chạy | |
| AC-P04-05 | REQ-P04-09..11 | TC-UNIT-COLOR-019, TC-GOLD-COLOR-003, TC-INT-COLOR-002 | Chưa chạy | |
| AC-P04-06 | REQ-P04-12, -13 | TC-GOLD-COLOR-004, TC-UNIT-COLOR-009, -020 | Chưa chạy | |
| AC-P04-07 | REQ-P04-12 | TC-UNIT-COLOR-007, -008, -021 | Một phần: -007, -008 đạt (T-P04-01); -021 chưa chạy | `crates/literaw-color/src/transfer.rs` |
| AC-P04-08 | REQ-P04-14 | TC-INT-COLOR-003 (thủ công) | Chưa chạy | |
| AC-P04-09 | REQ-P04-15 | TC-INT-PIPE-018, TC-GOLD-COLOR-005 | Chưa chạy | |
| AC-P04-10 | REQ-P04-16 | TC-UNIT-COLOR-010, -011, -022 | Chưa chạy | |
| AC-P04-11 | REQ-P04-17, -19 | TC-INT-COLOR-001, TC-INT-PIPE-003, TC-UNIT-COLOR-012, TC-INT-PIPE-019 | Chưa chạy | |
| AC-P04-12 | REQ-P04-18 | TC-GOLD-COLOR-001, -002 | Chưa chạy (002 chờ IMP-COL-006) | |
| AC-P04-13 | REQ-P04-20 | TC-PERF-COLOR-002 | Chưa chạy | |
| AC-P04-14 | §5 | TC-PERF-COLOR-001, -003 | Chưa chạy | |
| AC-P04-15 | REQ-P04-21 | TC-UNIT-COLOR-023 | Chưa chạy | |
| (contract) | REQ-P04-05, uniform | TC-UNIT-COLOR-024, -025 | Một phần: -025 đạt (`cargo test -p literaw-color`, T-P04-02); -024 chưa chạy | PR #31; `crates/literaw-color/src/cct.rs` |

## 2. Ngân sách
| Chỉ số | Mục tiêu (A / B / C) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N05+N06 @L2 | 0.2 / 0.4 / 1.5 ms | | | |
| N05+N06 @L0 24MP | 1.5 / 4 / 15 ms | | | |
| + DCP @L2 / @L0 | 0.4/4 · 1/10 · 3/40 ms | | | |
| N18 @L2 | 0.5 / 1.5 / 5 ms | | | |
| N18 @L0 24MP | 3 / 8 / 30 ms | | | |
| Bake LUT 33³ / 65³ | ≤ 30 / 150 ms | | | |
| Đổi profile → frame | ≤ 100 ms (B) | | | |

## 3. Golden/Ảnh
- Báo cáo spike moxcms (T-P04-08): năng lực ghi ICC ___ · LUT profile ___ · ΔE vs lcms2 ___ → quyết định Q-P04-05: ___
- ColorChecker SYN-CC: Luther max ___ · phi-Luther mean ___
- ColorChecker CC-RAW (`vn_neutral` v1 / `camera_matrix` báo cáo): bảng body × illuminant ___; ô da 1–2 (hue Lab, C*) ___
- WebView2 color management (Q-P04-07, colorimeter): ___
- Golden mới + người duyệt (Imaging): ___

## 4. i18n / Tooltip / Guide / A11y
- [x] `edit.profile.intensity`, `edit.profile.import_dcp`, `edit.profile.name.*`, `common.error.profile_invalid|icc_invalid` vi/en (T-P04-19)  - [x] guide `#profile-va-lut` (T-P04-19)  - [ ] bàn phím

## 5. Hiến chương
- [ ] 4.1–4.4  - [ ] 8.1 (không DCP/ICC bên thứ ba trong installer — license-gate)  - [ ] 9.3 (tên trung tính)  - [ ] 12.2 (fuzz DCP)

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P04-01…12 đã chốt 2026-12-17; CHG (T-P04-21).
- Verify: spike moxcms (T-P04-08: encode ICC v2/v4, đọc mAB/mBA, độ chính xác vs lcms2; fail → `tools/icc-gen`+lcms2); đo colorimeter WebView2 trong spike F02 (nếu không quản lý màu → N18 áp ICC màn hình); Legal xác nhận tên "AdobeRGB-compatible (1998)" và dữ liệu phổ X-Rite/BabelColor cho test nội bộ.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
