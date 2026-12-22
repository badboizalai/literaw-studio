---
id: PLAN-P12
spec: SPEC-P12
status: Approved
version: 0.3
---
# Kế hoạch kỹ thuật — SPEC-P12

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline | Đạt | Không mạng. |
| 1.4 Riêng tư | Đạt | Mặc định bỏ GPS + serial; không đường dẫn/tên máy trong tệp và log (REQ-P12-10, -11, -28). |
| 2.1 Không sửa gốc | Đạt | Nguồn/sidecar chỉ đọc (TC-INT-IO-003, TC-UNIT-IO-003). |
| 2.2 Không ghi đè im lặng | Đạt | `rename` mặc định; ghi đè chỉ sau lựa chọn rõ (BR-019). |
| 3.x Hiệu năng | Đạt | NFR-006/007 có TC-PERF; phân rã dùng số đo F01. |
| 4 Chất lượng ảnh | Đạt | ΔE vs N18, preview ≈ export, sharpen không halo (golden). |
| 9 License | Đạt có điều kiện | Chỉ thư viện BOM §16 #2/#5/#16; HEIF ngoài 1.0, WebP hoãn v1.x (DEC-047); libjpeg-turbo một phiên bản ghim chung với LibRaw (DEC-051). |
| 12.1 Tin cậy | Đạt | Ghi nguyên tử, lỗi từng ảnh không dừng job, hết đĩa tạm dừng hỏi. |
| 13 SDD | Đạt | Contracts trước code; schema sinh từ Rust. |

## 2. Thiết kế
### 2.1 Thành phần và luồng một job
```mermaid
flowchart LR
  UI["ExportDialog.svelte\n(preset, settings, ước tính, tên xem trước)"] -- exp_start --> JOB["literaw-app::export::Job\n(snapshot paramsVersion hoặc paramsSnapshot, seq, NameGenerator)"]
  JOB --> DEC["decode ảnh n+1 (P01 / literaw-decoder)"]
  JOB --> REN["P11 TileExporter (GPU, tuần tự)\nN17 resample (resize) → … → N18 (P04) → N19 sharpen (P12)"]
  REN -- "dải hàng 8/16-bit" --> ENC["Encoder = RowSink\nJPEG/TIFF/PNG/AVIF\n(tệp tạm)"]
  META["MetadataWriter\n(EXIF/XMP theo chính sách)"] --> ENC
  ICC["P04 ICC bytes"] --> ENC
  ENC --> COMMIT["fsync + rename nguyên tử\n(NameGenerator.resolve lần cuối)"]
  JOB -- "job://progress|done|failed|cancelled" --> UI
```
Vị trí mã: `crates/literaw-io/src/export/{settings.rs,validate.rs,size.rs,naming.rs,metadata/{read.rs,write.rs,xmp.rs},encode/{jpeg.rs,tiff.rs,png.rs,avif.rs,atomic.rs}}`, `crates/literaw-core/src/nodes/output_sharpen.rs` + `crates/literaw-gpu/shaders/output/sharpen.wgsl` (theo cây node/shader đã merge — không có crate `literaw-pipeline`), `crates/literaw-app/src/export/{job.rs,pipeline.rs,pause.rs,estimate.rs,presets.rs}`, command `exp_*` trong `crates/literaw-app/src/ipc/commands.rs` (DEC-162: `pub` command trong `ipc::commands`), `ui/src/lib/export/**`. `RowSink`/`TileExporter`/`ExportRender` lấy từ SPEC-P11 (`contracts/pyramid_types.rs`; vị trí crate theo P11 khi Approved).

### 2.2 Job và song song (REQ-P12-02, -17…-21)
- Một `Job` = danh sách `(imageId, paramsSnapshot)`; params lấy từ `paramsSnapshot` của `exp_start` nếu có (U08 hàng đợi bền, REQ-P12-29), nếu không từ session mở (snapshot `ParamStore` theo `paramsVersion`) hoặc đọc sidecar qua P13 (không mở session UI). Pause/cancel hủy ảnh dở + xóa `.literaw-tmp` ≤ 2 s, resume xuất lại ảnh dở từ đầu (REQ-P12-30).
- Pipeline 3 tầng giữa ảnh: decode(n+2) ‖ render GPU(n+1) ‖ encode+ghi(n) với kênh bounded; encode song song tối đa 2 (giảm 1 khi RAM khả dụng < 3 GB). Ước tính RAM 24MP: mosaic 2 × 48 MB + LibRaw 60 MB + dải P11 + bộ đệm encode (JPEG 2048 px ≈ 12 MB; TIFF 61MP 16-bit theo strip ≈ 30 MB) ≪ 2,5 GB.
- Hủy: `CancellationToken` chung → P11 dừng ≤ 200 ms; encoder kiểm token mỗi dải; `abort` xóa tệp tạm.
- Lỗi từng ảnh → `FailedItem`; lỗi ghi hệ thống (đĩa/quyền) → `JobHandle::pause(JobPauseReason::{Disk,Permission})` phát `job://paused{jobId, reason}` (F04 đã merge, DEC-049) chờ `exp_resume_after_error`; xung đột `ask` → `JobPauseReason::Conflict`, chi tiết `{imageId, candidateName}` qua `exp_pending_prompt{jobId}` (không đưa tên tệp vào event — REQ-P12-28), trả lời bằng `exp_resolve_conflict`.

### 2.3 Encoder (REQ-P12-05…-08)
- JPEG: `turbojpeg` (libjpeg-turbo 3.x — một phiên bản ghim chung với LibRaw, DEC-051; `turbojpeg.dll` + `spng.dll` đóng gói kèm, CHG-0025) nén từ buffer 8-bit toàn ảnh do encoder gom từ các dải (2048 px ≈ 12 MB; 24MP full ≈ 72 MB; 102MP ≈ 306 MB — vẫn trong giới hạn RAM job, không cần API scanline). ICC: `tj3SetICCProfile` nếu crate hỗ trợ, ngược lại chèn APP2 thủ công sau SOI/APP1.
- TIFF: crate `tiff` (phụ thuộc của `image`, BOM #5) — ghi strip theo dải, predictor ngang cho LZW/Deflate, tag 34675 ICC, tag 700 XMP, ExifIFD qua writer IFD tối thiểu (CHG-0025).
- PNG: crate `png` (phụ thuộc của `image`) — 16-bit big-endian, `iCCP`, `eXIf` (`Info::exif_metadata`, CHG-0025), `iTXt`; ghi theo dòng (`StreamWriter`).
- AVIF: `ravif` cần ảnh đầy đủ RGBA trong RAM; flag `export-avif`; tốc độ 6; 10-bit từ dải 16-bit; chỉ `srgb`, không ICC/`colr` (CHG-0025).
- Ghi nguyên tử: `CreateFileW` tệp tạm `FILE_ATTRIBUTE_HIDDEN` → `FlushFileBuffers` → `MoveFileExW(MOVEFILE_WRITE_THROUGH)` (thêm `REPLACE_EXISTING` chỉ khi ghi đè được chấp nhận).

### 2.4 Resize + sharpen (REQ-P12-12…-14)
- `output_size` thuần (bảng test) → `ExportRender{out_w,out_h,resample:Lanczos3}` cho P11; N17 gộp crop + resize (DEC-046).
- N19 GPU: chuyển L (Oklab) → Gaussian tách được σ theo bảng (× PPI/300 khi DPI > 300 cho in) → `d = L − blur`; ngưỡng nhiễu mềm `t = 0,004`; lực theo mức; giới hạn overshoot: kẹp `L_out` trong `[min_3×3 − 0,03, max_3×3 + 0,03]` (≈ ΔL* 3); mask da (nếu có) giảm lực `1 − 0,7·w`. Halo khai báo `3σ` (02 §3.2) cho `TilePlanner`.
- Tham chiếu CPU f64 cho golden.

### 2.5 Metadata (REQ-P12-10, -11, -22)
- Đọc nguồn một lần (P01 `ImageMeta` + EXIF thô kamadak-exif + XMP quick-xml); dựng danh sách trường theo `metadata-mapping.md` (bảng mã hóa trong Rust, test đối chiếu md).
- Ghi EXIF bằng writer IFD tối thiểu tự viết (BOM #2 fallback); không dùng `little_exif`, không thêm ngoại lệ `deny.toml` (CHG-0025).

### 2.6 Hộp thoại xuất (REQ-P12-24…-28)
- Svelte 5 runes, `bits-ui` Dialog/Select/RadioGroup; trạng thái `ExportSettings` (kiểu TS sinh); `exp_estimate` debounce 250 ms; `exp_preview_name` cho ảnh đầu.
- Ước tính: encode thử L3 của ảnh đầu (JPEG/AVIF) → bytes/px × px ra; TIFF/PNG không nén = công thức; thời gian theo bảng tốc độ đo được lưu trong `settings.performance.export_rate` (cập nhật sau mỗi job).

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Encode JPEG bằng `image` (jpeg-encoder thuần Rust) | Loại cho mặc định: chậm hơn libjpeg-turbo ~3–5×; giữ làm fallback khi DLL lỗi. |
| Resize trên CPU sau readback (`fast_image_resize`) | Loại cho export chính: thêm một lần resample và readback full-res; giữ `fast_image_resize` cho thumbnail U02. |
| HEIF qua libheif + x265 | Loại: GPL (Q-P12-01). |
| Ghi DateTime = thời điểm xuất | Loại: phá tất định (REQ-P12-22). |

## 3. Contracts
- `contracts/export_types.rs`, `contracts/export-settings.schema.json` (sinh), `contracts/export-presets.default.json`, `contracts/filename-template.md`, `contracts/metadata-mapping.md`.
- Dùng: SPEC-P11 `contracts/pyramid_types.rs` (`RowSink`, `ExportRender`), SPEC-P04 `contracts/color_types.rs` (`OutputTarget`, `icc_bytes_for`), SPEC-F04 `contracts/events.md` (`job://*`, `JobKind::{ExportSingle,ExportBatch}`, `JobPauseReason`), `error-codes.json` (`E_INVALID_ARG`, `E_EXPORT_DISK`, `E_PERMISSION`, `E_PRESET_INVALID`, `E_CANCELLED`, `E_UNKNOWN`), SPEC-P02 `contracts/params.schema.json` (`params/2` cho `paramsSnapshot`).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | validate settings, ánh xạ metadata, `output_size`, tên tệp + xung đột, preset JSON | TC-UNIT-EXP-001…005, TC-UNIT-IO-002, TC-UNIT-IO-003 |
| Integration | job/snapshot, crash ghi nguyên tử, đọc lại định dạng, AVIF, không PII, lỗi từng ảnh, hết đĩa, hủy, ước tính | TC-INT-EXP-001…009, TC-INT-IO-003, -009, -010, -011 |
| Golden | ICC/ΔE vs N18, resize alias, sharpen halo/MTF, tất định byte, preview ≈ export | TC-GOLD-EXP-001…005 |
| Perf | 100 × 24MP, 61MP TIFF16, encode JPEG | TC-PERF-EXP-001…003 |
| E2E | xung đột hỏi, preset, hộp thoại, bàn phím, crash khi xuất | TC-E2E-EXP-001…004, TC-E2E-007 |
Công cụ đọc lại: libjpeg-turbo/libtiff/libpng qua crate tương ứng, WIC qua PowerShell trên runner Windows; exiftool chỉ dùng trong CI làm công cụ kiểm (dev-only, không phân phối).

## 5. Rollout
- Feature flag `export-avif` (tắt mặc định 1.0 — DEC-047; khi bật chỉ `srgb` — CHG-0025).
- Settings `export.*` (06 §7): thêm `metadata_policy` (ánh xạ từ `strip_gps`), `last_settings` (JSON `ExportSettings`); migration: `strip_gps:true` → `allExceptGps`, `false` → `all`.
- Preset người dùng: `%APPDATA%/LiteRAW/export-presets/<id>.json` (lấy qua `AppPaths`, không bị xóa khi gỡ cài — DEC-132), `version: 1`.

## 6. Rủi ro & spike
- T-P12-01 (0,5 ngày): build `turbojpeg` trên MSVC (NASM) + cùng bản libjpeg-turbo với LibRaw (DEC-051); kiểm `ravif` nhúng ICC cho sRGB/P3 (Q-P12-03); `little_exif` ghi TIFF/PNG; đo encode JPEG 24MP.
- Phụ thuộc P11 `RowSink` và N17 resize — trước khi P11 xong, encoder test bằng `RowSink` giả nạp từ ảnh PNG 16-bit.
