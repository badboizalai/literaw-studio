---
id: VER-L02
spec: SPEC-L02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L02 (Nhập preset `.xmp`)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L02-01 | REQ-L02-01, REQ-L02-02 | TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001 | Đạt một phần | `crates/literaw-preset/tests/xmp_parse.rs`: 6/6 test xanh (4+ dạng XMP tương đương + UTF-8/UTF-16 BOM, 25/25 ca từ chối trong `testdata/xmp/hostile/` đúng `reason`, biên 1 MiB / sâu 64 / 10 000 nút, nhận diện `.lrtemplate`/`.dcp`/không `crs`). Fuzz `xmp_parse` cục bộ 47 s (213 368 lượt, 0 crash/OOM, ASan RSS 145 MB với `quarantine_size_mb=32`); lượt 1 giờ chờ job nightly (`.github/workflows/fuzz.yml`). |
| AC-L02-02 | REQ-L02-03, REQ-L02-04 | TC-UNIT-XMP-002, TC-UNIT-XMP-003 | Đạt | `crates/literaw-preset/tests/xmp_map.rs` (4/4): so khớp 1-1 `contracts/xmp-map.md` ↔ `resources/xmp/xmp_map.toml`, kiểm `params_schema()` + `rule_of != Never` + `wb.relative.*`, báo dòng lỗi khi target sai. `tests/xmp_import.rs` kiểm overlay hai lá, nhóm tone/color, lượng tử hóa integer, `load_preset` và áp bản vá giữ nguyên các lá khác. |
| AC-L02-03 | REQ-L02-05, REQ-L02-06 | TC-UNIT-PRESET-007, TC-UNIT-PRESET-008, TC-UNIT-XMP-004 | Đạt | `crates/literaw-preset/tests/xmp_import.rs` kiểm tone/presence, WB Custom/Auto/As Shot và WB tương đối đủ hai trường, kèm kẹp giá trị và coverage. |
| AC-L02-04 | REQ-L02-07 | TC-UNIT-PRESET-009 | Đạt | `crates/literaw-preset/tests/xmp_import.rs` kiểm chuẩn hóa 1e-4, trùng x lấy giá trị sau, bỏ identity, lấy mẫu PCHIP về 16 điểm và kẹp splits tăng nghiêm ngặt. Tên curve thiếu điểm được báo unsupported. |
| AC-L02-05 | REQ-L02-08, REQ-L02-09 | TC-UNIT-PRESET-010, TC-UNIT-PRESET-011 | Đạt | `crates/literaw-preset/tests/xmp_import.rs` kiểm đủ 24 lá HSL, SplitToning độc lập và ColorGrade ưu tiên trên path trùng ở cả hai thứ tự nguồn. |
| AC-L02-06 | REQ-L02-10…13 | TC-UNIT-PRESET-012, TC-UNIT-XMP-005 | Đạt | `crates/literaw-preset/tests/xmp_import.rs` kiểm detail, grain, vignette, grayscale, optics opt-in, tên Look, phân loại unsupported/unknown/clamped/invalid và metadata XMP. |
| AC-L02-07 | REQ-L02-14…16 | TC-INT-XMP-001, TC-UNIT-XMP-006 | Đạt một phần | `crates/literaw-preset/tests/xmp_import.rs` kiểm PV cũ, 68 trường COMMON_SET, coverage có CameraProfile và loại WB As Shot khỏi mẫu số. TC-INT-XMP-001 chờ bộ R1 do QA/Imaging xuất từ Lightroom/ACR có giấy phép. |
| AC-L02-08 | REQ-L02-17 | TC-GOLD-XMP-001 | skipped(license) (BLK-005) | `crates/literaw-testkit/tests/xmp_golden.rs` (3/3 test xanh), `testdata/golden/xmp/manifest.json` (`legal_approval.approved = false`, ngưỡng ΔE00 mean ≤ 3.0), `tools/xmp-ref/fetch.sh` (từ chối ghi vào repo, kiểm SHA-256). Chưa có bản tham chiếu được Legal duyệt bằng văn bản (BLK-005) nên lượt đối chiếu thực trả `skipped(license)`; luồng nhập → áp Amount 100 → render → lọc `unsupported != ∅` → báo cáo ΔE00 theo nhóm slider đã kiểm chứng trên fixture tổng hợp. |
| AC-L02-09 | REQ-L02-18 | TC-UNIT-XMP-007 | Đạt một phần | `crates/literaw-preset/tests/xmp_map.rs` (`clean_room_sources_transform_log_and_resources_hygiene`) + lệnh Node trong `testdata/xmp/README.md` đạt: `xmp_map.toml` có nguồn clean-room hợp lệ, mọi transform số ≠ `id` có dòng nhật ký §4, `Cargo.lock` và `resources/` sạch, 25 tệp từ chối có nguồn. Còn chờ manifest R1 và xác nhận Legal. |
| AC-L02-10 | REQ-L02-19, 20, 21, 24 | TC-E2E-XMP-001, TC-INT-XMP-002 | Đạt một phần | `crates/literaw-app/tests/xmp_import.rs` (3/3 xanh): kiểm nhập đơn (`TC-INT-XMP-001`: id `x_`, `crs:Name`/`crs:Group` chuẩn hóa, `provenance.source = import_xmp`, chính sách trùng Ask/Skip/Replace/KeepBoth, từ chối `.lrtemplate`/đuôi lạ/thiếu tệp) và nhập lô (`TC-INT-XMP-002`: `JobKind::PresetImportXmp` `"preset.import_xmp"`, tiến độ, hủy giữa chừng giữ preset đã nhập và ghi phần còn lại là hủy, `job://done` ≤ 16 KB, báo cáo từng tệp); `event_size.rs`, `jobs.rs`, `gen-contracts` (`apiVersion` 0.61.0) và `capability-audit` đạt. UI (T-L02-06): `TC-E2E-XMP-001` xanh ở `ui/tests/preset/xmp_import.test.ts` (Vitest: chọn tệp, hỏi trùng, 4 tab, sao chép không đường dẫn, axe) và `ui/e2e/preset/xmp_import.spec.ts` (Playwright với IPC giả: nhập thư mục, báo cáo, bàn phím, badge; chạy cục bộ, CI chưa chạy thư mục `ui/e2e/preset`). `pnpm i18n:check` 0 lỗi; ngân sách JS ≤ 250 KB đạt. Chưa kiểm: bộ 100 tệp thật trong cửa sổ ứng dụng. |
| AC-L02-11 | REQ-L02-22 | TC-UNIT-PRESET-015, TC-E2E-XMP-002 | Hoãn sau v1 (FR-121, CHG-0107) | |
| AC-L02-12 | REQ-L02-23 | TC-PERF-XMP-001 | Đạt một phần | `cargo bench -p literaw-preset --bench xmp_import -- --quick` đo parse + map một tệp 64 KiB, p95 = 0,584 ms trên 1.000 mẫu trước khi đồng bộ main và 5,316 ms sau khi đồng bộ main (chạy cùng các kiểm tra cục bộ). T-L02-08: lô 100 tệp 64 KiB (đọc + parse + map, một luồng, release) 119,6 ms; job lô thật của `literaw-app` (gồm lưu preset; tệp đệm khoảng trắng, đo tạm một lần, không commit) 64 ms, build dev. Frame time UI: `ui/e2e/preset/xmp_batch_perf.spec.ts` (Chromium headless, IPC giả, 100 sự kiện tiến độ + báo cáo 100 tệp) 153 khung, p95 16,7 ms, max 16,8 ms (≤ 33 ms). Chạy cục bộ; CI chưa chạy `ui/e2e/preset`. Chưa đo trên máy Tier B hay trong cửa sổ ứng dụng thật. |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| 1 tệp ≤ 64 KiB | ≤ 20 ms p95 | 0,584 ms p95 ban đầu / 5,316 ms p95 sau đồng bộ main (1.000 mẫu mỗi lần, release) | WSL2 Ubuntu 26.04.1, Ryzen 9 9950X3D | Đạt cục bộ |
| Lô 100 tệp | ≤ 3 s | 119,6 ms (đọc + parse + map, release); 64 ms job thật (dev) | WSL2, Ryzen 9 9950X3D (không phải Tier B) | Đạt cục bộ |
| Frame time UI khi nhập lô | ≤ 33 ms p95 (NFR-004) | 16,7 ms p95, max 16,8 ms (IPC giả) | WSL2, Chromium headless | Đạt cục bộ |
| Coverage XMP-SET | mean ≥ 90 %, min ≥ 75 % | | | |
| ΔE00 vs tham chiếu | mean ≤ 3 (NFR-036, DEC-094) | | | |
| Fuzz | 1 h sạch, RSS ≤ 64 MB | Trước khi cập nhật từ main: 213 368 lượt trong 47 s, 0 crash/OOM, ASan RSS 145 MB. Sau cập nhật: 57 446 lượt trong 21 s, 0 crash/OOM, ASan RSS 147 MB. Cả hai đo với `quarantine_size_mb=32`. | WSL Ubuntu 24.04 | RSS vượt 64 MB; chờ lượt 1 h trong job nightly |

## 3. Golden
- `testdata/golden/xmp/` (có điều kiện Legal duyệt BLK-005) — người duyệt Imaging: ___ · Legal: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] `common.xmp_import.*` + `preset.import.{xmp,badge_xmp}` vi/en (`locale.schema.json`)  - [ ] tooltip  - [ ] guide `#nhap-xmp-lut`  - [ ] dialog bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 9 clean-room: Legal ký nhật ký nguồn R1/R2  - [ ] Điều 12: fuzz `xmp_parse` sạch

## 6. Vấn đề tồn đọng & ngoại lệ
- **BLK-005 (Q6):** Chờ xác nhận bằng văn bản của Legal về dùng bản xuất Lightroom tự render cho `TC-GOLD-XMP-001`; khi chưa có, test `skipped(license)` và dùng đánh giá thị giác nội bộ, không chặn v1.
- **Hiệu chỉnh REA-02 (Q4):** Đo thực nghiệm `tint_table`, `IncrementalTemperature` (`−3·v`) và `GrainFrequency` (`100 − v`), ghi vào `contracts/clean-room-sources.md` §4 và `testdata/rea/*.csv`.
- **CHG cộng thêm SPEC-F04:** `CHG-0111` đã được Tech Lead duyệt và triển khai `JobKind::PresetImportXmp` (`"preset.import_xmp"`) ở T-L02-05 (PR #765).
- **Đồng bộ tài liệu sau triển khai (T-L02-10):** `06_DATA_MODEL_FORMATS.md` §4 (PV2012, Sharpness 1:1, `look.bw`), `02_UNIT_TEST_PLAN.md` (`TC-UNIT-PRESET-012`), `04_IMPLEMENTATION_PLAN.md` (`IMP-IO-009`).
- **Hoãn sau v1 (CHG-0107):** `FR-121` xuất `.xmp` (`REQ-L02-22`, `AC-L02-11`, `T-L02-09`), mask cục bộ (Q5), trộn kênh B&W `GrayMixer*` (Q8), kiểu tối góc Paint Overlay (Q9).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Legal: ___  PM: ___
