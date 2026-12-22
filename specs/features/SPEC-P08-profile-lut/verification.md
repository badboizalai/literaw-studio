---
id: VER-P08
spec: SPEC-P08
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P08

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P08-01 | REQ-P08-01, -02 | TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001 | Đạt một phần (6/6 `cube`, Linux cục bộ; fuzz `cube_parse` T-P08-03: 571 s, 63 185 045 lần chạy, 0 crash/OOM (Linux, RSS ≤ 512 MB); `hald_parse` chờ T-P08-11; mã `E_INVALID_ARG` qua IPC ở T-P08-12) | `cargo test -p literaw-io --test cube` |
| AC-P08-02 | REQ-P08-03, -14 | TC-UNIT-PRF-002 | Chưa chạy | |
| AC-P08-03 | REQ-P08-04, -05 | TC-UNIT-PRESET-018, TC-UNIT-PRF-003 | Đạt một phần (CPU: 6/6 `lut_tetra`, Linux cục bộ; CPU vs GPU ≤ 1e-5 chờ T-P08-08) | `cargo test -p literaw-color --test lut_tetra` |
| AC-P08-04 | REQ-P08-06, -07 | TC-UNIT-PRF-004 | Đạt (4/4 `look_encode`, Linux cục bộ) | `cargo test -p literaw-core --test look_encode` |
| AC-P08-05 | REQ-P08-08 | TC-UNIT-PRF-005 | Chưa chạy | |
| AC-P08-06 | REQ-P08-09 | TC-UNIT-PRF-006 | Đạt (5/5 `skin_protect`, Linux cục bộ; GPU parity ≤ 1e-5 chạy khi có adapter wgpu) | `cargo test -p literaw-color --test skin_protect` |
| AC-P08-07 | REQ-P08-10 | TC-GOLD-PRF-001 | Chưa chạy | |
| AC-P08-08 | REQ-P08-11, -12 | TC-INT-PRF-001 | Chưa chạy | |
| AC-P08-09 | REQ-P08-13 | TC-INT-PRF-002 | Đạt (thư viện, T-P08-09); IPC cube đạt (T-P08-12); Hald chờ T-P08-11 | `cargo test -p literaw-core --test lut_library` 2/2; `cargo test -p literaw-app --test look_ipc` 3/3 |
| AC-P08-10 | REQ-P08-15, -16 | TC-INT-PIPE-006, TC-INT-PIPE-019, TC-GOLD-PRF-002 | Chưa chạy | |
| AC-P08-11 | REQ-P08-17 | TC-PERF-PRF-001 | Chưa chạy | |
| AC-P08-12 | REQ-P08-30 | TC-GOLD-PRF-001 (mở rộng `color_stack`), TC-UNIT-PARAM-008, TC-UNIT-PRF-008 | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-PRF-007 | Đạt (3/3 `look_layout`, Linux cục bộ; schema `LutRecord` chưa so với contract) | `cargo test -p literaw-gpu --test look_layout` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N13 LUT 33³ @L0 24MP (A/B/C) | 4 / 10 / 40 ms | | | |
| N13 @L2 | 0,4 / 1 / 4 ms | | | |
| Kéo Amount → frame p95 | 16 / 33 / 60 ms | | | |
| Nhập 65³ · upload | ≤ 200 ms · ≤ 20 ms | | | |
| Parity | ≤ 1e-5/kênh; MT-1 mean ≤ 0,1 · p95 ≤ 0,5 | | | |
| Fuzz 1 h | 0 crash / OOM | | | |

## 3. Golden/Ảnh
- TC-GOLD-PRF-001 (G3 × SYN-LOOK, Δh ≤ 8° @60) + TC-GOLD-PRF-002 (G7 LUT-SET) — người duyệt Imaging: ___
- Spike S-P08-1 (resample 129→65, Q-P08-01 đã chốt native tới 65³ theo DEC-060): ΔE = ___ ; VRAM đo trên GPU thật = ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.profile.*` mới, `edit.hsl.skin_protect_scope`, `common.error.lut_invalid/hald_invalid`  - [ ] tooltip (gồm cập nhật `edit.hsl.skin_protect` bỏ tên nền tảng theo DEC-096)  - [ ] guide `05-look-va-lut`  - [ ] danh sách LUT điều hướng bàn phím

## 5. Hiến chương
- [ ] Điều 2.3, 4.1–4.4, 8.1 (asset), 9 (clean-room), 12.1 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P08-01…08 đã đóng ở `CHG-0017` (2026-12-19).
- Theo dõi thực thi / CHG tiếp theo: (1) CHG nhỏ mở rộng `DegradeReason::LutMissing` + `path?: Option<String>` vào SPEC-F04 trước T-P08-10; (2) Spike S-P08-1 đo ΔE resample 129→65 & VRAM; (3) CHG đồng bộ `SkinBand` v1 (P05) → `protect_weight` (DEC-058) sau hiệu chỉnh `IMP-COL-008`, cùng `03_COLOR_SCIENCE` §4 / `IMP-COL-004` / `05_API_CONTRACTS.md` §8 (T-P08-15).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
