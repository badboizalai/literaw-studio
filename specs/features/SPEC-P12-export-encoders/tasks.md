---
id: TASKS-P12
spec: SPEC-P12
status: Draft
---
# Tasks — SPEC-P12

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest run -p literaw-io -p literaw-app -p literaw-pipeline`, `pnpm test`); golden không regenerate; `cargo fmt`, `clippy -D warnings`, `cargo deny check` (khi thêm crate), `svelte-check`, ESLint (`no-literal-ui-string`, `require-help-key`) sạch; key i18n vi + en cùng PR; log/event không đường dẫn; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

Đồ thị: `01 → 02 → {03, 04, 05, 06}`; `01 → {07, 08}`; `{02, 07} → 09`; `{05, 06, 08, 09} → 10 → {11, 12}`; `10 → 13`; `{02, 03} → 14`; `{11, 12, 13, 14} → 15 → 16`.
IMP liên quan: IMP-IO-007, IMP-EXP-001, IMP-EXP-003.

## T-P12-01 — Spike: turbojpeg MSVC + DLL chung LibRaw, ravif ICC, little_exif TIFF/PNG
- **Refs:** REQ-P12-05, REQ-P12-07, REQ-P12-10, AC-P12-05, AC-P12-06
- **Depends:** SPEC-F01
- **Files:** `spikes/p12-encoders/**` (trên `main`, CHG-014), `specs/features/SPEC-P12-export-encoders/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Build `turbojpeg` (NASM) trên runner Windows, thử dùng chung libjpeg-turbo 3.x với LibRaw route B; đo encode JPEG 24MP q92 4:4:4; kiểm `ravif` có nhúng ICC; kiểm `little_exif` ghi ExifIFD/GPS vào TIFF/PNG. Kết luận cho Q-P12-03/Q-P12-07.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** n/a (spike)
- **DoD:**
  - [ ] Kết quả + số đo ghi verification §2
- **Trạng thái:** Todo

## T-P12-02 — `ExportSettings` + validate + sinh schema
- **Refs:** REQ-P12-01, AC-P12-01, `contracts/export_types.rs`, `contracts/export-settings.schema.json`
- **Depends:** T-P12-01, SPEC-F04
- **Files:** `crates/literaw-io/src/export/{mod.rs,settings.rs,validate.rs}`, `crates/literaw-io/tests/export_validate.rs`, `specs/features/SPEC-P12-export-encoders/contracts/export-settings.schema.json` (sinh)
- **Mô tả:** Kiểu Rust theo contract, `validate` trả mọi vi phạm với JSON Pointer, AVIF bị từ chối khi flag tắt; `gen-contracts` sinh schema + TS.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-001
- **DoD:**
  - [ ] DoD chung
  - [ ] `gen-contracts` + `git diff --exit-code` xanh
- **Trạng thái:** Todo

## T-P12-03 — `output_size` (resize) thuần
- **Refs:** REQ-P12-12, AC-P12-10, FR-141, BR-022
- **Depends:** T-P12-02
- **Files:** `crates/literaw-io/src/export/size.rs`, `crates/literaw-io/tests/export_size_table.rs`
- **Mô tả:** Mọi chế độ, half-up, không phóng to mặc định, tối thiểu 1 px; bảng ≥ 60 dòng + proptest tỉ lệ.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-003
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-04 — `NameGenerator`: mẫu, làm sạch, độ dài, xung đột
- **Refs:** REQ-P12-15, REQ-P12-16, AC-P12-12, AC-P12-13, BR-018, BR-019, `contracts/filename-template.md`
- **Depends:** T-P12-02
- **Files:** `crates/literaw-io/src/export/naming.rs`, `crates/literaw-io/tests/export_naming.rs`
- **Mô tả:** Parser token, bí danh (sau Q-P12-05), làm sạch Windows, NFC, cắt ≤ 240, tập tên đã dùng trong job, `rename`/`skip`/`ask`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IO-002, TC-UNIT-EXP-004, TC-INT-IO-011
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-05 — `MetadataWriter`: EXIF/XMP theo chính sách
- **Refs:** REQ-P12-10, REQ-P12-11, REQ-P12-22, AC-P12-08, AC-P12-09, BR-021, `contracts/metadata-mapping.md`
- **Depends:** T-P12-02, SPEC-P01
- **Files:** `crates/literaw-io/src/export/metadata/{read.rs,write.rs,xmp.rs,table.rs}`, `crates/literaw-io/tests/export_metadata.rs`, `crates/literaw-io/tests/fixtures/exif/**`
- **Mô tả:** Bảng trường mã hóa trong Rust, test đối chiếu `metadata-mapping.md`; Orientation/kích thước/Software/ColorSpace; bỏ MakerNote/IFD1/serial; XMP tối thiểu tất định.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-002, TC-INT-EXP-005
- **DoD:**
  - [ ] DoD chung
  - [ ] Danh sách cho phép: không trường ngoài bảng
- **Trạng thái:** Todo

## T-P12-06 — Preset xuất dựng sẵn + lưu/tải preset người dùng
- **Refs:** REQ-P12-24, REQ-P12-27, AC-P12-20, FR-144, `contracts/export-presets.default.json`
- **Depends:** T-P12-02
- **Files:** `crates/literaw-app/src/export/presets.rs`, `crates/literaw-app/src/commands/exp.rs` (`exp_preset_*`), `crates/literaw-app/tests/export_presets.rs`, `crates/literaw-app/resources/export-presets.default.json`
- **Mô tả:** Nạp preset dựng sẵn, CRUD preset người dùng (ghi nguyên tử, validate schema → `E_PRESET_INVALID`), nhớ settings lần cuối + migration `strip_gps`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-005
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-07 — Ghi nguyên tử + dọn tệp tạm
- **Refs:** REQ-P12-03, REQ-P12-04, AC-P12-03, AC-P12-04, NFR-029
- **Depends:** T-P12-01
- **Files:** `crates/literaw-io/src/export/encode/atomic.rs`, `crates/literaw-io/tests/export_atomic.rs`
- **Mô tả:** Tệp tạm ẩn cùng thư mục, `FlushFileBuffers`, `MoveFileExW` có/không thay thế; dọn tệp tạm mồ côi; nguồn mở chỉ-đọc.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-002, TC-INT-IO-003, TC-UNIT-IO-003
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-08 — Encoder JPEG (turbojpeg) + ICC APP2 chia đoạn
- **Refs:** REQ-P12-05, REQ-P12-08, AC-P12-05, AC-P12-07, FR-140, FR-145
- **Depends:** T-P12-01
- **Files:** `crates/literaw-io/src/export/encode/{jpeg.rs,icc_app2.rs}`, `crates/literaw-io/tests/encode_jpeg.rs`, `crates/literaw-io/benches/encode_jpeg.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** `RowSink` gom dải → nén; subsampling `auto`; Huffman tối ưu; progressive tùy chọn; chèn APP1 EXIF/XMP, APP2 ICC nhiều đoạn.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-003 (phần JPEG), TC-PERF-EXP-003
- **DoD:**
  - [ ] DoD chung
  - [ ] `cargo deny check` xanh
- **Trạng thái:** Todo

## T-P12-09 — Encoder TIFF 8/16 + PNG 8/16 (theo strip/dòng)
- **Refs:** REQ-P12-06, REQ-P12-08, AC-P12-05, AC-P12-07, NFR-007
- **Depends:** T-P12-02, T-P12-07
- **Files:** `crates/literaw-io/src/export/encode/{tiff.rs,png.rs}`, `crates/literaw-io/tests/encode_tiff_png.rs`
- **Mô tả:** TIFF strip + predictor + tag ICC/XMP/Exif; từ chối > 4 GB; PNG `StreamWriter` 16-bit + `iCCP`/`eXIf`/`iTXt`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-003 (phần TIFF/PNG), TC-INT-IO-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-10 — N19 output sharpening (WGSL + CPU tham chiếu)
- **Refs:** REQ-P12-13, REQ-P12-14, AC-P12-10, AC-P12-11, FR-142, DEC-020, DEC-037
- **Depends:** T-P12-03, SPEC-P11
- **Files:** `crates/literaw-pipeline/src/nodes/n19_sharpen.rs`, `crates/literaw-gpu/src/kernels/n19_sharpen.wgsl`, `crates/literaw-pipeline/tests/n19_sharpen.rs`, `crates/literaw-golden/tests/export_sharpen.rs`
- **Mô tả:** USM trên L Oklab, bảng σ, ngưỡng nhiễu, kẹp overshoot, mask da tùy chọn; khai báo halo 3σ cho `TilePlanner`; truyền `ExportRender.resample` cho N17.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-EXP-002, TC-GOLD-EXP-003
- **DoD:**
  - [ ] DoD chung
  - [ ] GPU vs CPU ΔE00 p95 ≤ 0,5
- **Trạng thái:** Todo

## T-P12-11 — Job xuất: snapshot, pipeline giữa ảnh, song song, lỗi từng ảnh, hủy
- **Refs:** REQ-P12-02, REQ-P12-17, REQ-P12-19, REQ-P12-20, AC-P12-02, AC-P12-14, AC-P12-16, IMP-EXP-001
- **Depends:** T-P12-10, T-P12-04, T-P12-05, T-P12-08, T-P12-09
- **Files:** `crates/literaw-app/src/export/{job.rs,pipeline.rs}`, `crates/literaw-app/src/commands/exp.rs`, `crates/literaw-app/tests/export_job.rs`
- **Mô tả:** `exp_start`/`exp_cancel`; snapshot params; decode‖render‖encode; tối đa 2 encode; `job://*` với `kind`; tóm tắt.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-EXP-001, TC-INT-EXP-006, TC-INT-EXP-008
- **DoD:**
  - [ ] DoD chung
  - [ ] `gen-contracts` xanh
- **Trạng thái:** Todo

## T-P12-12 — Hết đĩa / không quyền / xung đột `ask`: tạm dừng + tiếp tục
- **Refs:** REQ-P12-16, REQ-P12-18, AC-P12-13, AC-P12-15
- **Depends:** T-P12-11
- **Files:** `crates/literaw-app/src/export/pause.rs`, `crates/literaw-app/tests/export_pause.rs`
- **Mô tả:** Kiểm dung lượng trước; khi lỗi ghi hệ thống tạm dừng một lần; `exp_resolve_conflict`, `exp_resume_after_error`; event theo Q-P12-08.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IO-010, TC-INT-EXP-007
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-P12-13 — AVIF (flag `export-avif`)
- **Refs:** REQ-P12-07, AC-P12-06
- **Depends:** T-P12-11
- **Files:** `crates/literaw-io/src/export/encode/avif.rs`, `crates/literaw-io/tests/encode_avif.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** `ravif` 8/10-bit, ICC hoặc nclx theo kết luận spike; ẩn khỏi UI khi flag tắt.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-EXP-004
- **DoD:**
  - [ ] DoD chung
  - [ ] `cargo deny check` xanh
- **Trạng thái:** Todo

## T-P12-14 — Hộp thoại Xuất + ước tính + tên xem trước + i18n/tooltip
- **Refs:** REQ-P12-25, REQ-P12-26, REQ-P12-28, AC-P12-21, AC-P12-22, IMP-EXP-003, IMP-UI-016
- **Depends:** T-P12-02, T-P12-03, SPEC-U01
- **Files:** `ui/src/lib/export/{ExportDialog.svelte,FormatSection.svelte,SizeSection.svelte,MetaSection.svelte,DestinationSection.svelte,ConflictDialog.svelte}`, `ui/tests/export/*.test.ts`, `crates/literaw-app/src/export/estimate.rs`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Control theo spec §6 với `ToolKey`, ẩn theo định dạng, `exp_estimate` debounce, `exp_preview_name`, `Ctrl+Shift+E`; sửa nội dung tooltip `export.*` có sẵn theo Q-P12-06 khi UX duyệt.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-E2E-EXP-003, TC-E2E-EXP-004, TC-INT-EXP-009
- **DoD:**
  - [ ] DoD chung
  - [ ] axe 0 lỗi nghiêm trọng; tooltip ngắn ≤ 80 ký tự
- **Trạng thái:** Todo

## T-P12-15 — Golden + perf + E2E tổng (ΔE/ICC, tất định byte, preview ≈ export, 100 ảnh)
- **Refs:** REQ-P12-09, REQ-P12-21, REQ-P12-22, REQ-P12-23, AC-P12-07, AC-P12-17, AC-P12-18, AC-P12-19, AC-P12-13, AC-P12-20
- **Depends:** T-P12-11, T-P12-12, T-P12-13, T-P12-14
- **Files:** `crates/literaw-golden/tests/export_*.rs`, `crates/literaw-golden/manifests/g-exp.json`, `tools/bench/export_100/**`, `ui/e2e/export/*.spec.ts`
- **Mô tả:** Bộ golden ICC/ΔE (4 không gian × 3 định dạng), tất định byte 2 lần + khác adapter, preview ≈ export trên G-PYR, bench NFR-006/007, E2E xung đột/preset/crash khi xuất.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-EXP-001, TC-GOLD-EXP-004, TC-GOLD-EXP-005, TC-PERF-EXP-001, TC-PERF-EXP-002, TC-E2E-EXP-001, TC-E2E-EXP-002, TC-E2E-007
- **DoD:**
  - [ ] DoD chung
  - [ ] Số đo ghi verification §2
- **Trạng thái:** Todo

## T-P12-16 — Review cuối + điền verification
- **Refs:** AC-P12-01, AC-P12-22
- **Depends:** T-P12-15
- **Files:** `specs/features/SPEC-P12-export-encoders/verification.md`
- **Mô tả:** Reviewer + Legal kiểm metadata riêng tư, codec license, ma trận AC; chốt Câu hỏi mở.
- **Routing:** model=human · effort=medium · agent=reviewer
- **Test trước:** n/a
- **DoD:**
  - [ ] Mọi AC có bằng chứng hoặc lý do hoãn
- **Trạng thái:** Todo

## T-P12-CHG8-01 — `paramsSnapshot` + pause/cancel ≤ 2 s, tiếp tục sau crash (CHG-008)
- **Refs:** REQ-P12-02, REQ-P12-29, REQ-P12-30, AC-P12-23, AC-P12-24
- **Depends:** T-P12-11
- **Files:** `crates/literaw-app/src/export/{job.rs,pipeline.rs}`, `crates/literaw-app/src/commands/exp.rs`, `crates/literaw-app/tests/export_job.rs`
- **Mô tả:** `exp_start` nhận `paramsSnapshot?`; hủy ảnh dở + xóa `.literaw-tmp` ≤ 2 s khi pause/cancel; resume xuất lại ảnh dở từ đầu; test tiếp tục sau crash (sidecar sửa sau khi xếp hàng ⇒ xuất theo bản chụp).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-010 (đề xuất, `paramsSnapshot`), TC-INT-EXP-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo
