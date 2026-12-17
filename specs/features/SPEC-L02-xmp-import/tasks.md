---
id: TASKS-L02
spec: SPEC-L02
status: Draft
---
# Tasks — SPEC-L02 (Nhập preset `.xmp`)

Routing SDD §7.2: parser an toàn/transform = Sonnet high; bảng dữ liệu + test = Haiku; UI = Sonnet medium; clean-room/golden = human (Legal, Imaging). **DoD chung:** test "Test trước" xanh; fmt, clippy -D warnings, `pnpm check`; không `unwrap()`; không chuỗi hardcode; cập nhật `tasks.md`, RTM, `verification.md`. **Chặn bởi:** T-L01-03 (validate/migrate preset), T-L01-06 (thư viện), T-F04-06 (Job).

```mermaid
flowchart LR
  01-->02-->04
  01-->03-->04-->05-->06
  04-->07
  05-->08
  06-->08
  04-->09
  08-->10
```

## T-L02-01 — Bộ XMP-SET tự tạo + bộ độc + nhật ký nguồn (REA-01)
- **Refs:** REQ-L02-16, REQ-L02-18, contracts/clean-room-sources.md
- **Depends:** —
- **Files:** `testdata/xmp/set/*.xmp`, `testdata/xmp/hostile/*`, `testdata/xmp/README.md`, `testdata/rea/*.csv`
- **Mô tả:** Tạo ≥ 30 preset bằng phần mềm bản quyền hợp lệ, mỗi tệp chỉnh nhóm slider khác nhau (cơ bản, WB, curve, HSL, grading, detail, effects, lens, B&W, film, PV cũ); 25 tệp độc viết tay; ghi người tạo/ngày; không commit preset thương mại.
- **Routing:** model=human · effort=medium · agent=— (QA + Imaging)
- **Test trước:** — (dữ liệu đầu vào cho TC-INT-XMP-001)
- **DoD:**
  - [ ] ≥ 30 tệp + README nguồn; Legal xác nhận nguồn R1
- **Trạng thái:** Todo

## T-L02-02 — `xmp_map.toml` v1 + validator CI (target tồn tại, lớp preset, nguồn)
- **Refs:** REQ-L02-03, REQ-L02-18, AC-L02-02, AC-L02-09, contracts/xmp-map.md
- **Depends:** T-L02-01, T-L01-01
- **Files:** `resources/xmp/xmp_map.toml`, `crates/literaw-io/src/preset/xmp/map.rs`, `crates/literaw-io/tests/xmp_map.rs`
- **Mô tả:** Chuyển bảng `contracts/xmp-map.md` sang TOML; test so khớp bảng người ↔ máy; kiểm `target` trong schema P02 và lớp ≠ never; kiểm `source` + nhật ký cho transform ≠ id.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-UNIT-XMP-002, TC-UNIT-XMP-007
- **DoD:**
  - [ ] Test xanh; fmt, clippy
- **Trạng thái:** Todo

## T-L02-03 — Parser XMP an toàn (quick-xml, namespace theo URI, giới hạn) + fuzz `xmp_parse`
- **Refs:** REQ-L02-01, REQ-L02-02, REQ-L02-21, AC-L02-01
- **Depends:** T-L02-01
- **Files:** `crates/literaw-io/src/preset/xmp/parse.rs`, `fuzz/fuzz_targets/xmp_parse.rs`, `crates/literaw-io/tests/xmp_parse.rs`
- **Mô tả:** Theo plan §2.3; UTF-16 BOM; nhận diện `.lrtemplate`/`.dcp`/không `crs`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001
- **DoD:**
  - [ ] Test xanh; fuzz 1 h sạch, RSS ≤ 64 MB
  - [ ] fmt, clippy; không `unwrap()`
- **Trạng thái:** Todo

## T-L02-04 — Ánh xạ + transform + ImportReport + coverage
- **Refs:** REQ-L02-04…REQ-L02-15, AC-L02-03, AC-L02-04, AC-L02-05, AC-L02-06
- **Depends:** T-L02-02, T-L02-03, T-L01-03
- **Files:** `crates/literaw-io/src/preset/xmp/{map,transform,report}.rs`, `crates/literaw-io/tests/xmp_import.rs`, `crates/literaw-io/benches/xmp_import.rs`
- **Mô tả:** Theo plan §2.4: ưu tiên ColorGrade, WB theo `WhiteBalance`, `points255`, PV cũ, `requires_target`, `extra.xmp_unknown`, coverage theo COMMON_SET.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-007, TC-UNIT-PRESET-008, TC-UNIT-PRESET-009, TC-UNIT-PRESET-010, TC-UNIT-PRESET-011, TC-UNIT-PRESET-012, TC-UNIT-XMP-003, TC-UNIT-XMP-004, TC-UNIT-XMP-005, TC-UNIT-XMP-006, TC-PERF-XMP-001 (phần criterion)
- **DoD:**
  - [ ] Test xanh; ≤ 20 ms/tệp
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L02-05 — IPC nhập tệp/lô (Job), id `x_`, trùng ⇒ hỏi, provenance
- **Refs:** REQ-L02-19, REQ-L02-20, AC-L02-10
- **Depends:** T-L02-04, T-L01-06, T-F04-06
- **Files:** `crates/literaw-app/src/preset/xmp_commands.rs`, `src-tauri/src/commands.rs`, `ui/src/lib/bindings.ts` (sinh), tests
- **Mô tả:** `preset_import_file` nhận `.xmp`; `preset_import_xmp_batch` job hủy được; tên từ `crs:Name`, thư mục `crs:Group`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-XMP-001, TC-INT-XMP-002
- **DoD:**
  - [ ] Test xanh; bindings không lệch
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L02-06 — UI `ImportReportDialog` + badge + i18n vi/en + guide `#nhap-xmp`
- **Refs:** REQ-L02-15, REQ-L02-24, AC-L02-10, spec §6
- **Depends:** T-L02-05, T-L01-12
- **Files:** `ui/src/lib/preset/ImportReportDialog.svelte`, `ui/src/lib/preset/*.test.ts`, `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/09-preset-va-ngu-canh.md`, `docs/05-ux/user-guide/en/09-preset-va-ngu-canh.md`, `e2e/preset/xmp_import.spec.ts`
- **Mô tả:** Tóm tắt, 4 tab, sao chép báo cáo; key `preset.import.*` mới; tooltip 4 trường.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-XMP-001
- **DoD:**
  - [ ] Test xanh; `pnpm i18n:check` xanh; axe sạch
- **Trạng thái:** Todo

## T-L02-07 — Golden có điều kiện NFR-036 (script tải tham chiếu, ΔE theo nhóm, skip license)
- **Refs:** REQ-L02-17, AC-L02-08, BLK-005
- **Depends:** T-L02-04
- **Files:** `crates/literaw-golden/tests/xmp.rs`, `testdata/golden/xmp/manifest.json`, `tools/xmp-ref/fetch.sh`
- **Mô tả:** Theo plan §2.5; chỉ chạy khi `LITERAW_XMP_REF_DIR` có và Legal đã duyệt; báo cáo artifact.
- **Routing:** model=haiku · effort=medium · agent=test-writer (người duyệt: Imaging + Legal)
- **Test trước:** TC-GOLD-XMP-001
- **DoD:**
  - [ ] Test chạy/skip đúng; không commit bản tham chiếu
- **Trạng thái:** Todo

## T-L02-08 — Perf lô 100 tệp + UI không chặn
- **Refs:** REQ-L02-23, AC-L02-12
- **Depends:** T-L02-05, T-L02-06
- **Files:** `e2e/perf/xmp_batch.spec.ts`
- **Mô tả:** Đo lô 100 tệp trên Tier B, frame time trong lúc nhập.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-XMP-001
- **DoD:**
  - [ ] Đạt ngân sách; số đo ghi verification
- **Trạng thái:** Todo

## T-L02-09 — Xuất `.xmp` (cờ `xmp-export`, v1) + round-trip
- **Refs:** REQ-L02-22, AC-L02-11
- **Depends:** T-L02-04
- **Files:** `crates/literaw-io/src/preset/xmp/export.rs`, `crates/literaw-app/src/preset/xmp_commands.rs`, tests
- **Mô tả:** Theo plan §2.6; kiểm thủ công mở trên Lightroom Classic (ghi bằng chứng).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-015, TC-E2E-XMP-002
- **DoD:**
  - [ ] Round-trip ≤ 1e-3; cờ mặc định tắt
- **Trạng thái:** Todo

## T-L02-10 — Review clean-room (Legal) + verification + CHG đề xuất tài liệu
- **Refs:** REQ-L02-18, AC-L02-09, spec §9
- **Depends:** T-L02-08
- **Files:** `specs/features/SPEC-L02-xmp-import/verification.md`, `specs/changes/` (CHG đề xuất cho 06_DATA_MODEL §4 và TC-UNIT-PRESET-012 — chỉ tạo tệp)
- **Mô tả:** Legal duyệt nhật ký nguồn; điền verification; mở CHG.
- **Routing:** model=human · effort=low · agent=— (Legal + Tech Lead)
- **Test trước:** TC-UNIT-XMP-007
- **DoD:**
  - [ ] Ký duyệt Legal; verification + RTM cập nhật
- **Trạng thái:** Todo
