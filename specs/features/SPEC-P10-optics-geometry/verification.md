---
id: VER-P10
spec: SPEC-P10
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P10

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P10-01 | REQ-P10-01 | TC-UNIT-OPT-001 | Chưa chạy | |
| AC-P10-02 | REQ-P10-02 | TC-INT-OPT-001 | Chưa chạy | |
| AC-P10-03 | REQ-P10-03, -04, -05 | TC-UNIT-OPT-002 | Chưa chạy | |
| AC-P10-04 | REQ-P10-06 | TC-GOLD-OPT-001 | Chưa chạy | |
| AC-P10-05 | REQ-P10-07 | TC-UNIT-OPT-003 | Chưa chạy | |
| AC-P10-06 | REQ-P10-08, -09 | TC-UNIT-GEO-001 | Một phần (D4 xanh; phần crop REQ-09 chờ T-P10-03) | `crates/literaw-core/tests/geom_orientation.rs`: `cargo test -p literaw-core --test geom_orientation` → 3 passed |
| AC-P10-07 | REQ-P10-10, -11, -12, -17 | TC-UNIT-GEO-002, TC-GOLD-GEO-001 | Chưa chạy | |
| AC-P10-08 | REQ-P10-13, -14 | TC-UNIT-GEO-003 | Chưa chạy | |
| AC-P10-09 | REQ-P10-15, -16 | TC-UNIT-GEO-004 | Chưa chạy | |
| AC-P10-10 | REQ-P10-18 | TC-UNIT-GEO-005 | Chưa chạy | |
| AC-P10-11 | REQ-P10-20 | TC-INT-PIPE-009, TC-INT-GEO-001 | Chưa chạy | |
| AC-P10-12 | REQ-P10-19 | TC-PERF-GEO-001 | Chưa chạy | |
| (contract) | uniform layout | TC-UNIT-GEO-006 | Pass (T-P10-01, Linux: `cargo test -p literaw-core --test geom_layout`; `cargo test -p literaw-app` pass sau fix import `schemars`/`CropRect`/`LensMatchReason`) | `filter` → `filter_mode` (từ khóa WGSL), cần CHG |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nạp DB · tìm profile | ≤ 300 ms · ≤ 5 ms | | | |
| N02 @L0 (A/B/C) | 1 / 3 / 8 ms | | | |
| N17 @L2 | 0,4 / 1 / 3 ms | | | |
| N17 export 24MP Lanczos-3 + TCA | 25 / 60 / 180 ms | | | |
| Kéo slider → frame p95 | 16 / 33 / 60 ms | | | |
| Hình học · round-trip | < 0,3 px · < 0,01 px | | | |
| Khớp lens | ≥ 80 % đúng · ≤ 2 % sai | | | |

## 3. Golden/Ảnh
- TC-GOLD-GEO-001, TC-GOLD-OPT-001 — người duyệt Imaging: ___
- **V-P10-Q01** (Spike S-P10-1 / `T-P10-18`, chuẩn hóa bán kính `R_n`/`R_n_vig` trên 5 ống kính FF/APS-C/MFT): kết luận ___ ; người duyệt Imaging + Legal: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.crop.*`, `edit.optics.*` mới  - [ ] tooltip  - [ ] guide `07-ong-kinh-va-cat`  - [ ] ghi công lensfun DB trong About (Legal, `V-P10-Q03`)  - [ ] crop điều khiển được bằng bàn phím (U-spec)

## 5. Hiến chương
- [ ] Điều 3, 4.1, 4.2, 4.3, 4.4, 8.1 (DB CC-BY-SA tách rời), 9 (clean-room), 10, 12.1 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Mọi câu hỏi mở Q-P10-01…09 đã đóng (CHG-0019, 2026-12-19). Hạng mục xác minh trước khi phát hành:
  - **V-P10-Q01** (`T-P10-18` / S-P10-1): xác minh hộp đen công thức chuẩn hóa bán kính `R_n`/`R_n_vig` trên ảnh lưới thật 5 ống kính (FF/APS-C/MFT) trước khi chốt `T-P10-07`.
  - **V-P10-Q03** (`T-P10-17`): ADR clean-room lensfun + DB tách rời (đề xuất) và tệp ghi công CC-BY-SA 3.0 (`resources/lensfun-db/ATTRIBUTION.md` + About) do Legal + Tech Lead ký.
  - **V-P10-Q06**: UX rà soát cảm giác slider phối cảnh (`PERSPECTIVE_MAX_DEG = 30°`, `DEFAULT_F35_MM = 28 mm`) trước khi bật cờ tính năng `geom.perspective`.
  - Follow-up: CHG nhỏ tương thích ngược bổ sung `outOfBounds?: boolean` cho `dev://render-state` (F04/P02); `defringe` dọc trục (FR-055), DNG opcode list và `perspective.aspect` (FR-059) hoãn v1.1.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
