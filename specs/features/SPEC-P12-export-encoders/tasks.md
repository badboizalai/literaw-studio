---
id: TASKS-P12
spec: SPEC-P12
status: Active
---
# Tasks — SPEC-P12

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest run -p literaw-io -p literaw-app -p literaw-core -p literaw-gpu`, `pnpm test`); golden không regenerate; `cargo fmt`, `clippy -D warnings`, `cargo deny check` (khi thêm crate), `svelte-check`, ESLint (`no-literal-ui-string`, `require-help-key`) sạch; key i18n vi + en cùng PR; log/event không đường dẫn; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

Đồ thị (khớp `Depends` từng task): `01 → 02 → {03, 04, 05, 06}`; `01 → 07`; `{01, 02} → 08`; `{02, 07} → 09`; `03 → 10`; `{04, 05, 07, 08, 09, 10} → 11 → {12, 13, CHG8-01}`; `{02, 03, 04, 06, 08} → 14`; `{11, 12, 13, 14} → 15 → 16` (`CHG8-01 → 16`). Phụ thuộc ngoài spec ghi bằng ID task (F01, F04, F05, P01, P04, P11, P13, U01).
IMP liên quan: IMP-IO-007, IMP-EXP-001, IMP-EXP-003.

## T-P12-01 — Spike: turbojpeg MSVC + DLL chung LibRaw, ravif ICC, little_exif TIFF/PNG
- **Refs:** REQ-P12-05, REQ-P12-07, REQ-P12-10, AC-P12-05, AC-P12-06
- **Depends:** T-F01-03, T-F01-04
- **Files:** `spikes/p12-encoders/**` (trên `main`, CHG-014), `specs/features/SPEC-P12-export-encoders/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Build `turbojpeg` (NASM) trên runner Windows, dùng chung **một** bản libjpeg-turbo 3.x ghim với LibRaw route B (DEC-051); đo encode JPEG 24MP q92 4:4:4; kiểm `ravif` có nhúng ICC cho sRGB/P3 (Q-P12-03 đã chốt giới hạn sRGB/P3); kiểm `little_exif` ghi ExifIFD/GPS vào TIFF/PNG. Kết quả trái DEC-051/Q-P12-03 → mở CHG, không tự đổi spec.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** kịch bản đo (spike): `dumpbin /dependents` chỉ một bản libjpeg-turbo; encode 24MP q92 4:4:4 × 5 lần (median); AVIF sRGB/P3 đọc lại `colr` bằng libavif; TIFF/PNG ghi bằng `little_exif` đọc lại bằng kamadak-exif.
- **DoD:**
  - [x] Kết quả + số đo ghi verification §2
- **Trạng thái:** Done (PR #123)

## T-P12-02 — `ExportSettings` + validate + sinh schema
- **Refs:** REQ-P12-01, AC-P12-01, `contracts/export_types.rs`, `contracts/export-settings.schema.json`
- **Depends:** T-P12-01, T-F04-02, T-F04-04
- **Files:** `crates/literaw-io/src/export/{mod.rs,settings.rs,validate.rs}`, `crates/literaw-io/tests/export_validate.rs`, `specs/features/SPEC-P12-export-encoders/contracts/export-settings.schema.json` (sinh)
- **Mô tả:** Kiểu Rust theo contract, `validate` trả mọi vi phạm với JSON Pointer (wire `E_INVALID_ARG`, `params:{path, reason}` — DEC-154), AVIF bị từ chối khi flag tắt hoặc khi `colorSpace` ∉ {`srgb`, `displayP3`} (`reason:"avif_color_space"`, Q-P12-03); `gen-contracts` sinh schema + TS.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-001
- **DoD:**
  - [ ] DoD chung
  - [ ] `gen-contracts` + `git diff --exit-code` xanh
- **Trạng thái:** Done (PR #129)

## T-P12-03 — `output_size` (resize) thuần
- **Refs:** REQ-P12-12, AC-P12-10, FR-141, BR-022
- **Depends:** T-P12-02
- **Files:** `crates/literaw-io/src/export/size.rs`, `crates/literaw-io/tests/export_size_table.rs`
- **Mô tả:** Mọi chế độ, half-up, không phóng to mặc định, tối thiểu 1 px; bảng ≥ 60 dòng + proptest tỉ lệ.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-003
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #134)

## T-P12-04 — `NameGenerator`: mẫu, làm sạch, độ dài, xung đột
- **Refs:** REQ-P12-15, REQ-P12-16, AC-P12-12, AC-P12-13, BR-018, BR-019, `contracts/filename-template.md`
- **Depends:** T-P12-02
- **Files:** `crates/literaw-io/src/export/naming.rs`, `crates/literaw-io/tests/export_naming.rs`
- **Mô tả:** Parser token, bí danh `{name}`/`{seq:N}` (DEC-048, Q-P12-05), từ chối token tự do, làm sạch Windows, NFC, cắt ≤ 240, tập tên đã dùng trong job, `rename`/`skip`/`ask`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IO-002, TC-UNIT-EXP-004, TC-INT-IO-011
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #138)

## T-P12-05 — `MetadataWriter`: EXIF/XMP theo chính sách
- **Refs:** REQ-P12-10, REQ-P12-11, REQ-P12-22, AC-P12-08, AC-P12-09, BR-021, `contracts/metadata-mapping.md`
- **Depends:** T-P12-02, T-P01-10, T-P01-12
- **Files:** `crates/literaw-io/src/export/metadata/{read.rs,write.rs,xmp.rs,table.rs}`, `crates/literaw-io/tests/export_metadata.rs`, `crates/literaw-io/tests/fixtures/exif/**`
- **Mô tả:** Bảng trường mã hóa trong Rust, test đối chiếu `metadata-mapping.md`; Orientation/kích thước/Software/ColorSpace; bỏ MakerNote/IFD1; bỏ serial/CameraOwnerName ở mọi chính sách trừ `all` (Q-P12-09, Q-P01-08); XMP tối thiểu tất định. EXIF dựng bằng writer IFD tối thiểu, không dùng `little_exif` (CHG-0025).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-002, TC-INT-EXP-005
- **DoD:**
  - [ ] DoD chung
  - [ ] Danh sách cho phép: không trường ngoài bảng
- **Trạng thái:** Done (PR #143)

## T-P12-06 — Preset xuất dựng sẵn + lưu/tải preset người dùng
- **Refs:** REQ-P12-24, REQ-P12-27, AC-P12-20, FR-144, `contracts/export-presets.default.json`
- **Depends:** T-P12-02, T-F04-04
- **Files:** `crates/literaw-app/src/export/presets.rs`, `crates/literaw-app/src/ipc/commands.rs` (`exp_preset_*`, DEC-162), `crates/literaw-app/tests/export_presets.rs`, `crates/literaw-app/resources/export-presets.default.json`
- **Mô tả:** Nạp preset dựng sẵn, CRUD preset người dùng trong `%APPDATA%/LiteRAW/export-presets/` lấy qua `AppPaths` (DEC-132; ghi nguyên tử, validate schema → `E_PRESET_INVALID`), nhớ settings lần cuối + migration `strip_gps`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-EXP-005
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #146)

## T-P12-07 — Ghi nguyên tử + dọn tệp tạm
- **Refs:** REQ-P12-03, REQ-P12-04, AC-P12-03, AC-P12-04, NFR-029
- **Depends:** T-P12-01, T-P13-05
- **Files:** `crates/literaw-io/src/export/encode/atomic.rs`, `crates/literaw-io/tests/export_atomic.rs`
- **Mô tả:** Tệp tạm ẩn cùng thư mục, `FlushFileBuffers`, `MoveFileExW` có/không thay thế; dọn tệp tạm mồ côi; nguồn mở chỉ-đọc. Theo cùng mẫu `write_atomic` của sidecar (`crates/literaw-io/src/sidecar/write.rs`, T-P13-05) nhưng ghi theo luồng; không sửa mã sidecar.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-002, TC-INT-IO-003, TC-UNIT-IO-003
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #151)

## T-P12-08 — Encoder JPEG (turbojpeg) + ICC APP2 chia đoạn
- **Refs:** REQ-P12-05, REQ-P12-08, AC-P12-05, AC-P12-07, FR-140, FR-145
- **Depends:** T-P12-01, T-P12-02, T-P04-09
- **Files:** `crates/literaw-io/src/export/encode/{jpeg.rs,icc_app2.rs}`, `crates/literaw-io/tests/encode_jpeg.rs`, `crates/literaw-io/benches/encode_jpeg.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** `RowSink` gom dải → nén; subsampling `auto`; Huffman tối ưu; progressive tùy chọn; chèn APP1 EXIF/XMP, APP2 ICC nhiều đoạn.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-003 (phần JPEG), TC-PERF-EXP-003
- **DoD:**
  - [ ] DoD chung
  - [x] `cargo deny check` xanh
- **Trạng thái:** Done (PR #316)

## T-P12-09 — Encoder TIFF 8/16 + PNG 8/16 (theo strip/dòng)
- **Refs:** REQ-P12-06, REQ-P12-08, AC-P12-05, AC-P12-07, NFR-007
- **Depends:** T-P12-02, T-P12-07, T-P04-09
- **Files:** `crates/literaw-io/src/export/encode/{tiff.rs,png.rs}`, `crates/literaw-io/tests/encode_tiff_png.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** TIFF strip + predictor + tag ICC/XMP/Exif; từ chối > 4 GB; PNG `StreamWriter` 16-bit + `iCCP`/`eXIf`/`iTXt`; `eXIf` ghi bằng crate `png` (`Info::exif_metadata`), không dùng `little_exif` (CHG-0025).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-003 (phần TIFF/PNG), TC-INT-IO-009
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #326)

## T-P12-10 — N19 output sharpening (WGSL + CPU tham chiếu)
- **Refs:** REQ-P12-13, REQ-P12-14, AC-P12-10, AC-P12-11, FR-142, DEC-020, DEC-037
- **Depends:** T-P12-03, T-P11-11, T-P11-13, T-P04-10
- **Files:** `crates/literaw-core/src/nodes/output_sharpen.rs`, `crates/literaw-gpu/shaders/output/sharpen.wgsl`, `crates/literaw-core/tests/output_sharpen.rs`, `crates/literaw-golden/tests/export_sharpen.rs`
- **Mô tả:** USM trên L Oklab, bảng σ, ngưỡng nhiễu, kẹp overshoot, mask da tùy chọn (không có mask M04 → bỏ qua `skin_protect`, không lỗi); khai báo halo 3σ cho `TilePlanner`; truyền `ExportRender.resample` cho N17 (resize trong N17 — DEC-046).
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-EXP-002, TC-GOLD-EXP-003 (+ unit CPU tham chiếu: `none` bit-identical, overshoot ΔL* ≤ 3)
- **DoD:**
  - [ ] DoD chung
  - [x] GPU vs CPU ΔE00 p95 ≤ 0,5
- **Trạng thái:** Partial (PR #585) — N19 xong, TC-GOLD-EXP-002/003 xanh; `ExportRender.resample` (Mitchell > 8×) chưa nối vào N17, xem `verification.md` §6

## T-P12-11 — Job xuất: snapshot, pipeline giữa ảnh, song song, lỗi từng ảnh, hủy
- **Refs:** REQ-P12-02, REQ-P12-17, REQ-P12-19, REQ-P12-20, AC-P12-02, AC-P12-14, AC-P12-16, IMP-EXP-001
- **Depends:** T-P12-10, T-P12-04, T-P12-05, T-P12-07, T-P12-08, T-P12-09, T-F04-06, T-P11-13, T-P13-02, T-P11-19
- **Files:** `crates/literaw-app/src/export/{mod.rs,job.rs,pipeline.rs}`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/tests/export_job.rs`
- **Mô tả:** `exp_start`/`exp_cancel`; snapshot params (session hoặc sidecar qua P13 loader); decode‖render‖encode; tối đa 2 encode; `job://*` qua `JobRegistry` F04 với `JobKind::{ExportSingle,ExportBatch}`; tóm tắt `ExportJobSummary` trong `job://done`.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-EXP-001, TC-INT-EXP-006, TC-INT-EXP-008
- **DoD:**
  - [ ] DoD chung
  - [x] `gen-contracts` xanh
- **Trạng thái:** Partial (PR #596, PR #648, PR #703) — job, pipeline và renderer Develop thật (`export/develop.rs`, gắn trong `main.rs`) xong: `exp_start` xuất DNG đã chỉnh qua `DevelopTileSource`. Còn lại: N02 (ảnh có profile ống kính kèm vignette, bật mặc định, bị từ chối `E_INVALID_ARG`), các chỉnh sửa bộ thực thi chưa chạy, và đo 61MP; xem `verification.md` §6

## T-P12-12 — Hết đĩa / không quyền / xung đột `ask`: tạm dừng + tiếp tục
- **Refs:** REQ-P12-16, REQ-P12-18, AC-P12-13, AC-P12-15
- **Depends:** T-P12-11
- **Files:** `crates/literaw-app/src/export/pause.rs`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/tests/export_pause.rs`
- **Mô tả:** Kiểm dung lượng trước; khi lỗi ghi hệ thống tạm dừng một lần; `JobHandle::pause(JobPauseReason::{Disk,Permission,Conflict})` → `job://paused` (DEC-049, Q-P12-08); `exp_pending_prompt`, `exp_resolve_conflict`, `exp_resume_after_error`; tên tệp chỉ qua command, không qua event/log.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IO-010, TC-INT-EXP-007
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #607)

## T-P12-13 — AVIF (flag `export-avif`)
- **Refs:** REQ-P12-07, AC-P12-06
- **Depends:** T-P12-01, T-P12-11
- **Files:** `crates/literaw-io/src/export/encode/avif.rs`, `crates/literaw-io/tests/encode_avif.rs`, `crates/literaw-io/Cargo.toml`, `crates/literaw-io/src/export/validate.rs`, `crates/literaw-io/tests/export_validate.rs`
- **Mô tả:** `ravif` 8/10-bit, chỉ sRGB, không ICC/`colr`; `validate` từ chối AVIF + `displayP3` (`avif_color_space`) (CHG-0025); flag tắt mặc định (DEC-047); ẩn khỏi UI khi flag tắt.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-EXP-004
- **DoD:**
  - [x] DoD chung
  - [x] `cargo deny check` xanh
- **Trạng thái:** Done (PR #612)

## T-P12-14 — Hộp thoại Xuất + ước tính + tên xem trước + i18n/tooltip
- **Refs:** REQ-P12-25, REQ-P12-26, REQ-P12-28, AC-P12-21, AC-P12-22, IMP-EXP-003, IMP-UI-016
- **Depends:** T-P12-02, T-P12-03, T-P12-04, T-P12-06, T-P12-08, T-U01-04, T-U01-08, T-F05-12
- **Files:** `ui/src/lib/export/{ExportDialog.svelte,FormatSection.svelte,SizeSection.svelte,MetaSection.svelte,DestinationSection.svelte,ConflictDialog.svelte}`, `ui/tests/export/*.test.ts`, `crates/literaw-app/src/export/estimate.rs`, `crates/literaw-app/src/ipc/commands.rs` (`exp_estimate`, `exp_preview_name`), `crates/literaw-app/tests/export_estimate.rs`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Control theo spec §6 với `ToolKey`, ẩn theo định dạng, `exp_estimate` debounce, `exp_preview_name`, mở bằng `Ctrl+E` (action `file.export` của U01); sửa nội dung tooltip `export.*` có sẵn theo Q-P12-06 (bỏ WebP/ProPhoto, giữ key; `export.meta.copyright` là control chính sách metadata — Q-P12-10); lỗi hiển thị `common.error.*` (DEC-154).
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-E2E-EXP-003, TC-E2E-EXP-004, TC-INT-EXP-009
- **DoD:**
  - [x] DoD chung
  - [x] axe 0 lỗi nghiêm trọng; tooltip ngắn ≤ 80 ký tự
- **Trạng thái:** Done (PR #343)

## T-P12-15 — Golden + perf + E2E tổng (ΔE/ICC, tất định byte, preview ≈ export, 100 ảnh)
- **Refs:** REQ-P12-09, REQ-P12-21, REQ-P12-22, REQ-P12-23, AC-P12-07, AC-P12-17, AC-P12-18, AC-P12-19, AC-P12-13, AC-P12-20
- **Depends:** T-P12-11, T-P12-12, T-P12-13, T-P12-14, T-P11-16
- **Files:** `crates/literaw-golden/tests/export_*.rs`, `crates/literaw-golden/manifests/g-exp.json`, `tools/bench/export_100/**`, `ui/e2e/export/*.spec.ts`
- **Mô tả:** Bộ golden ICC/ΔE (4 không gian × 3 định dạng), tất định byte 2 lần + khác adapter, preview ≈ export trên G-PYR, bench NFR-006/007, E2E xung đột/preset/crash khi xuất.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-EXP-001, TC-GOLD-EXP-004, TC-GOLD-EXP-005, TC-PERF-EXP-001, TC-PERF-EXP-002, TC-E2E-EXP-001, TC-E2E-EXP-002, TC-E2E-007
- **DoD:**
  - [ ] DoD chung
  - [ ] Số đo ghi verification §2
- **Trạng thái:** Partial (PR #645, #732, #762) — đã kiểm tra tất định cùng adapter và ghi TIFF nguyên tử khi kill tiến trình; phần 2 đã chuyển N04, N04N và N05..N13 của export sang GPU qua `DevelopGpu` dùng chung và đo trên Windows (RTX 5070 Ti 24 MP JPEG 1,39 s DX12 / 1,30 s Vulkan, 61 MP Bayer TIFF16 2,95 s / 2,86 s, RAM ≤ 2,5 GB; vẫn chưa đạt ngưỡng render P11 ≤ 0,9 / 2,3 s và X-Trans DX12 lùi CPU). Còn golden màu/preview, tất định trên GPU thứ hai, đo Tier B/RAW thật và E2E ứng dụng (xem verification).

## T-P12-16 — Review cuối + điền verification
- **Refs:** AC-P12-01, AC-P12-22
- **Depends:** T-P12-15, T-P12-CHG8-01
- **Files:** `specs/features/SPEC-P12-export-encoders/verification.md`
- **Mô tả:** Reviewer + Legal kiểm metadata riêng tư (serial — Q-P12-09), codec license (DEC-047/051/053), ma trận AC; Image Scientist duyệt lại vị trí resize N17 (DEC-046).
- **Routing:** model=opus · effort=medium · agent=reviewer (Legal/Image Scientist ký tay)
- **Test trước:** kiểm: ma trận AC §1 đủ bằng chứng; TC-INT-EXP-005 (riêng tư) và TC-GOLD-EXP-004 (tất định) xanh trên CI
- **DoD:**
  - [ ] Mọi AC có bằng chứng hoặc lý do hoãn
- **Trạng thái:** Partial (PR #674) — đã rà soát ma trận AC; chờ TC-GOLD-EXP-004 chạy render trên CI và Legal/Image Scientist ký duyệt.

## T-P12-CHG8-01 — `paramsSnapshot` + pause/cancel ≤ 2 s, tiếp tục sau crash (CHG-008)
- **Refs:** REQ-P12-02, REQ-P12-29, REQ-P12-30, AC-P12-23, AC-P12-24
- **Depends:** T-P12-11
- **Files:** `crates/literaw-app/src/export/{job.rs,pipeline.rs}`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/tests/export_job.rs`
- **Mô tả:** `exp_start` nhận `paramsSnapshot?`; hủy ảnh dở + xóa `.literaw-tmp` ≤ 2 s khi pause/cancel; resume xuất lại ảnh dở từ đầu; test tiếp tục sau crash (sidecar sửa sau khi xếp hàng ⇒ xuất theo bản chụp).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-EXP-010 (đề xuất, `paramsSnapshot`), TC-INT-EXP-008, TC-INT-EXP-011 (đề xuất, resume)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #635)

## T-P12-CHG25-01 — Áp CHG-0025 vào SPEC-P12, metadata-mapping và DEC-051
- **Refs:** CHG-0025
- **Depends:** T-P12-01
- **Files:** `specs/features/SPEC-P12-export-encoders/{spec,plan,tasks}.md`, `specs/features/SPEC-P12-export-encoders/contracts/metadata-mapping.md`, `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`, `specs/changes/CHG-0025*`
- **Mô tả:** áp CHG-0025 (REQ-P12-07, REQ-P12-10, AC-P12-06, AC-P12-08, DEC-051; Files và mô tả của T-P12-05, -06, -07). Chuyển CHG-0025 thành thư mục có `proposal.md` để `speclint locked` nhận.
- **Routing:** model=sonnet · effort=medium · agent=docs
- **Test trước:** n/a
- **DoD:** speclint 0 lỗi; mọi mục "Sau" trong CHG có mặt trong tài liệu đích, không đổi gì ngoài CHG.
- **Trạng thái:** Done (PR #275)
