---
id: SPEC-P12
title: Xuất ảnh — encoder JPEG/TIFF/PNG (AVIF tùy chọn), resize + output sharpening, metadata EXIF/XMP, nhúng ICC, đặt tên và ghi tệp an toàn
status: Draft
version: 0.2
owner: Tech Lead (A) · Core Engineer (R, encoder/metadata) · Image Scientist (R, resize/sharpen) · Frontend Engineer (R, hộp thoại) · QA (C) · Legal (C, codec/metadata)
refs:
  fr: [FR-140, FR-141, FR-142, FR-143, FR-144, FR-145, FR-146, FR-147, FR-139, FR-009]
  us: [US-082, US-083, US-084, US-086, US-087, US-081]
  nfr: [NFR-006, NFR-007, NFR-027, NFR-029, NFR-034, NFR-039, NFR-048, NFR-051, NFR-056]
  adr: [ADR-001, ADR-005, ADR-007]
---
# SPEC-P12 — Xuất ảnh: encoder, metadata, ICC, đặt tên tệp

> Thuật ngữ: Concept Clarity §2 (**Export**: đường render full-res theo tile; **Preview ≈ Export**), `02_IMAGE_PIPELINE` §3 (N17–N20), §6 (tile export); SPEC-P11 (`TileExporter`, `RowSink`); SPEC-P04 (N18 đích màu, ICC do dự án sinh — REQ-P04-21); BR-018…BR-022, BR-034, BR-035; DEC-020 (output sharpening thuộc P12), DEC-030 (`job://*`).

## 1. Bối cảnh & mục tiêu
Photographer cưới (P2) giao 300–500 ảnh JPEG/lần, ảnh viện (P1) cần TIFF 16-bit cho in, người mới (P6) đăng Zalo/Facebook. Xuất phải **đúng** (kích thước ±1 px, ICC đúng, màu khớp preview), **an toàn** (không ghi đè, không đụng ảnh gốc/sidecar, không để tệp hỏng mang tên thật khi crash/hết đĩa), **riêng tư** (mặc định xóa GPS) và **đủ nhanh** (100 ảnh 24MP JPEG 2048 px ≤ 6 phút Tier B — NFR-006).
P12 sở hữu: kiểu `ExportSettings`, lõi job xuất (`exp_start`/`exp_cancel`/`exp_estimate`), resize (tham số + toán kích thước), output sharpening (N19), encoder (N20), metadata/ICC, đặt tên, xung đột, ghi nguyên tử, preset xuất và hộp thoại xuất cho một hoặc nhiều ảnh đang chọn. Giao diện hàng đợi nhiều job, tạm dừng/tiếp tục, batch sync thuộc U08.

## 2. Phạm vi
- Trong phạm vi:
  - `ExportSettings` (Rust là nguồn, JSON Schema/TS sinh — DEC-012) + kiểm tra hợp lệ; preset xuất dựng sẵn (Web, In, Zalo, Facebook, Instagram — FR-144) + lưu/tải preset người dùng.
  - Encoder: JPEG (turbojpeg — libjpeg-turbo, BOM #5) 8-bit; TIFF 8/16-bit (không nén/LZW/Deflate); PNG 8/16-bit; AVIF 8/10-bit (ravif, sau feature flag `export-avif`, Should).
  - Nhúng ICC do P04 cung cấp (sRGB/Display P3/AdobeRGB-compatible/Rec.2020) vào JPEG (APP2), TIFF (tag 34675), PNG (iCCP), AVIF (colr).
  - Metadata: đọc EXIF/XMP nguồn (kamadak-exif, quick-xml), ghi lại (little_exif + XMP tối thiểu) theo chính sách `all | all_except_gps | copyright_only | none`; viết lại Orientation, kích thước, Software, ColorSpace; bỏ MakerNote, thumbnail IFD1, serial (trừ `all`).
  - Resize (cạnh dài/cạnh ngắn/rộng×cao/%/MP, không phóng to mặc định) — tính kích thước ở P12, thực hiện resample trong N17 của P11 (Q-P12-04); DPI ghi vào metadata.
  - Output sharpening N19 (Screen/Matte/Glossy × Thấp/Chuẩn/Cao, tắt được; bảo vệ da theo DEC-037 khi có mask) — DEC-020.
  - Đặt tên theo mẫu BR-018, làm sạch tên Windows, xung đột (`rename`/`skip`/`ask`), đích (thư mục chọn / cạnh ảnh gốc / thư mục con).
  - Ghi nguyên tử (tệp tạm + fsync + rename), dọn tệp tạm, hết đĩa/quyền, lỗi từng ảnh không dừng job, hủy ≤ 2 s.
  - Lõi job xuất: `exp_start`, `exp_cancel`, `exp_estimate`, event `job://progress|done|failed|cancelled` với `kind` `export.single`/`export.batch` (DEC-030); song song có giới hạn RAM (FR-147).
  - Hộp thoại Xuất (CMP Export dialog) cho ảnh đang chọn ở Thư viện/Develop: control + tooltip, ước tính dung lượng/thời gian, xem trước tên tệp.
- **Ngoài phạm vi (Out of scope):**
  - HEIF/HEVC encode (Q-P12-01), WebP (FR-140 ghi v1; libwebp chưa có trong BOM — Q-P12-02), JPEG XL encode, contact sheet (FR-149).
  - Watermark chữ/ảnh (FR-146 — v1), watermark dùng thử (FR-183, thuộc spec License).
  - Preset mạng xã hội theo thông số nền tảng cập nhật (FR-148 — v1; P12 chỉ cung cấp 3 preset cơ bản FR-144).
  - Màn hình hàng đợi nhiều job, tạm dừng/tiếp tục, tiếp tục sau crash, batch apply/sync (U08, `exp_pause`/`exp_resume`/`exp_queue_list`). Các `kind` do U08 điều phối (`batch.sync`, `batch.autosync`, `batch.face_group`) không do P12 phát — P12 chỉ phát `export.single|export.batch` và cung cấp điểm dừng (REQ-P12-30); giao diện `exp_pause`/`exp_resume`/`exp_queue_list` thuộc U08.
  - Soft-proof, CMYK, ICC máy in tùy ý làm đích (v1, P04 Q-P04-06).
  - Pipeline render/tile/ngân sách VRAM (P11); đích màu N18 (P04).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P12-01 | Ubiquitous | `ExportSettings` SHALL được định nghĩa bằng Rust (`literaw-io::export::settings`, `serde` + `schemars`), JSON Schema và kiểu TS SHALL được sinh; `exp_start`/`exp_estimate` SHALL từ chối toàn bộ settings không hợp lệ bằng `E_INVALID_ARG{path, reason}` trước khi tạo job. | DEC-012, FR-140 |
| REQ-P12-02 | Event | WHEN `exp_start{imageIds\|sessionIds, settings}` hợp lệ, hệ thống SHALL trả `{jobId, total}` ≤ 100 ms, chụp `paramsVersion` của mỗi ảnh tại thời điểm bắt đầu — và, nếu có `paramsSnapshot`, dùng bản chụp đó thay cho `paramsVersion` (REQ-P12-29) — (chỉnh tiếp không ảnh hưởng job), và phát `job://progress{jobId, kind:'export.single'\|'export.batch', done, total, etaS, current:imageId}` ≤ 10 lần/s. | FR-139, DEC-030, BR-035, CHG-008 |
| REQ-P12-03 | Ubiquitous | Mỗi tệp xuất SHALL được ghi vào tệp tạm `.<tên>.literaw-tmp` cùng thư mục đích, `FlushFileBuffers`, rồi đổi tên nguyên tử sang tên cuối; không thời điểm nào tệp mang tên cuối chứa dữ liệu dở dang; tệp tạm mồ côi (> 24 h hoặc của job đã kết thúc) SHALL được dọn khi khởi động/khi xuất lại vào thư mục đó. | NFR-029, BR-019, TC-E2E-007 |
| REQ-P12-04 | Ubiquitous | Xuất SHALL không mở ảnh gốc hay sidecar ở chế độ ghi và SHALL không thay đổi nội dung, mtime của chúng. | BR-020, NFR-029 |
| REQ-P12-05 | Ubiquitous | JPEG SHALL mã hóa bằng libjpeg-turbo (crate `turbojpeg`, cùng DLL libjpeg-turbo với LibRaw nếu tương thích ABI — Q-P12-07) 8-bit, chất lượng 1–100 (mặc định 92), subsampling `auto` (4:4:4 khi chất lượng ≥ 90, 4:2:0 khi thấp hơn) \| 4:4:4 \| 4:2:2 \| 4:2:0, Huffman tối ưu, baseline; tùy chọn progressive. | FR-140, 06_DATA_MODEL §7 |
| REQ-P12-06 | Ubiquitous | TIFF SHALL hỗ trợ RGB 8-bit và 16-bit, nén Không/LZW/Deflate (predictor ngang), ghi theo strip từ dải hàng của `RowSink`; ảnh > 4 GB SHALL bị từ chối bằng `E_INVALID_ARG{reason:'tiff_too_large'}` (không BigTIFF ở 1.0). PNG SHALL hỗ trợ RGB 8-bit và 16-bit. | FR-140, NFR-007 |
| REQ-P12-07 | Optional | WHERE feature `export-avif` bật, hệ thống SHALL xuất AVIF 8/10-bit bằng `ravif` (chất lượng 1–100, tốc độ mặc định 6), nhúng ICC hoặc nclx tương ứng không gian màu; HEIF SHALL không được cung cấp ở 1.0. | FR-140, BOM §16 #5, Q-P12-01 |
| REQ-P12-08 | Ubiquitous | Tệp xuất SHALL nhúng ICC do dự án sinh (P04 REQ-P04-21) khớp `colorSpace` khi `embed_icc` = true (mặc định): JPEG qua APP2 `ICC_PROFILE` chia đoạn ≤ 65 519 byte, TIFF tag 34675, PNG `iCCP`, AVIF `colr`; mô tả profile trung tính (vd. "LiteRAW sRGB"). | FR-145, US-084, REQ-P04-21 |
| REQ-P12-09 | Ubiquitous | Màu tệp xuất (giải mã bằng lcms2 theo ICC nhúng) so với tham chiếu CPU của N18 cùng đích SHALL đạt ΔE00 mean ≤ 0,5 và max ≤ 1,0 (JPEG q ≥ 90 tính sau làm mờ 2 px để loại nhiễu nén; TIFF/PNG 16-bit không làm mờ). | FR-145, NFR-039 |
| REQ-P12-10 | Ubiquitous | Metadata xuất SHALL theo chính sách (`metadata.policy`, mặc định `all_except_gps` — BR-021): `all` giữ EXIF/XMP chuẩn; `all_except_gps` bỏ GPS IFD và `exif:GPS*`/`xmp` vị trí; `copyright_only` chỉ Artist/Copyright/`dc:creator`/`dc:rights`; `none` không ghi EXIF/XMP (vẫn nhúng ICC). Mọi chính sách SHALL: Orientation = 1, PixelX/YDimension = kích thước ra, Software = "LiteRAW Studio <version>", ColorSpace = 1 (sRGB) hoặc 0xFFFF; bỏ MakerNote, thumbnail IFD1; bỏ BodySerialNumber/LensSerialNumber/CameraOwnerName trừ `all`. | FR-146, BR-021, US-086, metadata-mapping.md |
| REQ-P12-11 | Ubiquitous | Tệp xuất SHALL không chứa đường dẫn, tên người dùng Windows, tên máy hay dữ liệu chỉnh sửa (params/sidecar) trong metadata; XMP chỉ gồm trường liệt kê trong `contracts/metadata-mapping.md`. | NFR-048, DEC-025 |
| REQ-P12-12 | Ubiquitous | Resize SHALL tính kích thước ra từ ảnh sau crop theo chế độ `none` \| `long_edge` \| `short_edge` \| `width_height` (vừa khung, giữ tỉ lệ) \| `percent` \| `megapixels`, làm tròn half-up, chính xác ±1 px so với công thức (cạnh kia theo tỉ lệ), tối thiểu 1 px; SHALL không phóng to trừ khi `allow_upscale` = true (BR-022) — khi không phóng to, giữ kích thước gốc; DPI (mặc định 300) ghi vào XResolution/YResolution, không đổi pixel. | FR-141, BR-022, US-082 |
| REQ-P12-13 | Ubiquitous | Resample đầu ra SHALL là Lanczos-3 trong linear, gộp vào lần resample duy nhất của N17 (P11, `ExportRender.resample`) để tránh resample hai lần; Mitchell SHALL là tùy chọn nội bộ cho thu nhỏ > 8×. | 02_PIPELINE §3, Q-P12-04 |
| REQ-P12-14 | Ubiquitous | Output sharpening (N19) SHALL là USM trên kênh L (Oklab) trong không gian đầu ra, bán kính σ theo bảng (Screen 0,5/0,6/0,7 px, Matte 1,0/1,2/1,4 px, Glossy 0,8/1,0/1,2 px cho Thấp/Chuẩn/Cao, điều chỉnh theo PPI khi có DPI), có ngưỡng nhiễu và giới hạn overshoot sao cho quanh biên tương phản cao ΔL* vượt quá giá trị biên ≤ 3; WHERE có mask da (M04) và `skin_protect` bật, lực SHALL nhân `1 − 0,7·w_da` (DEC-037); `sharpen.for = none` SHALL tắt hoàn toàn (bit-identical với không node). | FR-142, US-087, DEC-020, DEC-037 |
| REQ-P12-15 | Ubiquitous | Tên tệp SHALL sinh từ mẫu với token `{original}`, `{date:<fmt>}` (ngày chụp, fallback mtime), `{seq:<0…>}` (độ rộng theo số chữ số `0`), `{camera}`, `{preset}`, `{rating}`; ký tự cấm Windows `\ / : * ? " < > \|` và ký tự điều khiển SHALL thay bằng `_`, tên dành riêng (CON, PRN, AUX, NUL, COM1–9, LPT1–9) thêm `_`, khoảng trắng/dấu chấm cuối bị bỏ, Unicode chuẩn hóa NFC; đường dẫn đầy đủ SHALL ≤ 240 ký tự bằng cách cắt phần `{original}`; token không hợp lệ SHALL bị báo lỗi khi kiểm tra settings. | BR-018, FR-143, US-083, NFR-027 |
| REQ-P12-16 | Event | WHEN tên đích đã tồn tại (trên đĩa hoặc đã được ảnh khác trong cùng job chọn), hệ thống SHALL áp `overwrite`: `rename` (mặc định) thêm `-1`, `-2`… trước phần mở rộng; `skip` bỏ ảnh và ghi vào tóm tắt; `ask` tạm dừng job và hỏi (Đổi tên / Bỏ qua / Ghi đè, có "Áp dụng cho tất cả"); ghi đè chỉ xảy ra sau khi người dùng chọn rõ trong hộp thoại. | BR-019, FR-143 |
| REQ-P12-17 | Unwanted | IF một ảnh lỗi (decode, render, encode, ghi) THEN hệ thống SHALL xóa tệp tạm của ảnh đó, ghi lỗi `{imageId, code}` vào tóm tắt, tiếp tục các ảnh còn lại, và `job://done.summary` SHALL có `{ok, skipped, failed:[{imageId, code}]}`; UI SHALL hiển thị lỗi bằng `common.error.*` (DEC-011). | FR-009, FR-139 |
| REQ-P12-18 | Unwanted | IF ghi thất bại do hết dung lượng hoặc không có quyền THEN hệ thống SHALL xóa tệp tạm, đánh dấu ảnh `E_EXPORT_DISK`/`E_PERMISSION`, và tạm dừng các ảnh còn lại để hỏi (Thử lại / Đổi thư mục / Hủy) thay vì lặp lại lỗi cho mọi ảnh; trước khi bắt đầu SHALL cảnh báo khi dung lượng trống < ước tính × 1,2. | TC-INT-IO-010, FR-139 |
| REQ-P12-19 | Event | WHEN người dùng hủy job (`exp_cancel`), hệ thống SHALL dừng render (P11 ≤ 200 ms) và encode của ảnh đang chạy, xóa tệp tạm, giữ các tệp đã hoàn tất và phát `job://cancelled` trong ≤ 2 s. | FR-139, US-081, BR-035 |
| REQ-P12-20 | Ubiquitous | Job xuất SHALL chạy render GPU tuần tự từng ảnh (P11 `TileExporter`) và encode/ghi song song tối đa 2 ảnh (pipeline: render ảnh n+1 trong khi encode ảnh n), giới hạn RAM toàn job ≤ 2,5 GB; khi RAM khả dụng < 3 GB, encode song song SHALL giảm về 1. | FR-147 |
| REQ-P12-21 | Ubiquitous | Xuất 100 ảnh 24MP JPEG q90 cạnh dài 2048 px SHALL ≤ 6 phút trên Tier B và ≤ 3 phút trên Tier A (tính từ `exp_start` tới `job://done`, ảnh đã chỉnh preset thường không AI); 1 ảnh 61MP TIFF 16-bit full-size SHALL ≤ 8 s trên Tier B. | NFR-006, NFR-007, FR-147 |
| REQ-P12-22 | Ubiquitous | Cùng ảnh, params, settings, adapter và phiên bản, tệp xuất SHALL giống hệt từng byte giữa các lần chạy (metadata không chứa thời điểm xuất; DateTime = DateTimeOriginal nếu có); pixel giữa các GPU SHALL ±1 LSB (8-bit) cho pipeline không AI. | NFR-034, DEC-033 |
| REQ-P12-23 | Ubiquitous | Ảnh xuất (thu về kích thước preview, giải mã theo ICC) so với preview `settled` cùng params SHALL đạt SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0 với JPEG q ≥ 90 và TIFF/PNG. | NFR-039, BR-034 |
| REQ-P12-24 | Event | WHEN người dùng chọn preset xuất, hệ thống SHALL điền toàn bộ settings; preset dựng sẵn SHALL gồm `web` (JPEG 85, sRGB, cạnh dài 2048, Screen/Chuẩn), `print` (JPEG 95, AdobeRGB-compatible, không resize, 300 DPI, Glossy/Chuẩn), `zalo`, `facebook`, `instagram` (JPEG, sRGB, kích thước theo `contracts/export-presets.default.json`); preset người dùng SHALL lưu/tải dạng JSON hợp lệ theo schema trong `%APPDATA%/LiteRAW/export-presets/`. | FR-144, US-082 |
| REQ-P12-25 | Event | WHEN người dùng mở hộp thoại Xuất (menu, `Ctrl+Shift+E`), hệ thống SHALL hiển thị control định dạng, chất lượng, subsampling, độ sâu bit, nén, không gian màu, nhúng ICC, resize, cho phép phóng to, DPI, sharpen, metadata, đích, mẫu tên, xung đột, preset; xem trước tên tệp đầu tiên và ước tính dung lượng/thời gian (`exp_estimate`, cập nhật ≤ 300 ms sau thay đổi); control không áp dụng cho định dạng đã chọn SHALL ẩn. | FR-140…FR-146, NFR-051 |
| REQ-P12-26 | Ubiquitous | `exp_estimate` SHALL trả `{bytes, seconds}` với sai số dung lượng ≤ ±25 % (JPEG/AVIF, từ encode thử ảnh L3) và ±5 % (TIFF/PNG không nén); thời gian từ bảng tốc độ đo của máy. | FR-140 |
| REQ-P12-27 | Ubiquitous | Settings xuất gần nhất SHALL được ghi nhớ trong `settings.export` (06 §7: `quality:92`, `sharpen_for:"screen"`, `embed_icc:true`, `strip_gps:true` → ánh xạ `metadata.policy`), và hộp thoại SHALL mở với giá trị đó. | FR-144, 06_DATA_MODEL §7 |
| REQ-P12-28 | Ubiquitous | Mọi control hộp thoại Xuất SHALL có `ToolKey` 4 trường (DEC-007, tooltip ngắn ≤ 80 ký tự — DEC-010) trỏ tới `10-xu-ly-hang-loat-va-xuat-anh#xuat-anh`, điều khiển được hoàn toàn bằng bàn phím; log/event của job SHALL không chứa đường dẫn hay tên tệp (chỉ `jobId`, `imageId`). | DEC-007, DEC-010, NFR-048, NFR-051, NFR-056 |
| REQ-P12-29 | Event | WHEN `exp_start` có `paramsSnapshot?: Record<ImageId, ParamsJson>`, hệ thống SHALL xuất mỗi ảnh theo tham số trong bản chụp (không đọc lại sidecar/session), từ chối `E_INVALID_ARG{path}` nếu thiếu khóa cho ảnh nào trong `imageIds`; vắng `paramsSnapshot` ⇒ hành vi cũ (chụp `paramsVersion`). Không đổi `ExportSettings`. | CHG-008, DEC-110, AC-U08-17 |
| REQ-P12-30 | Event | WHEN nhận pause/cancel, lõi xuất SHALL ngừng nhận ảnh mới, hủy ảnh dở và xóa tệp tạm `.literaw-tmp` ≤ 2 s (mục tiêu hủy ≤ 200 ms theo REQ-F04-11); khi resume SHALL xuất lại ảnh dở từ đầu. | CHG-008, REQ-P12-03, REQ-F04-11 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P12-01** (REQ-P12-01) — Given 40 settings sai (quality 0/101, bits 12, colorSpace "prophoto", template `{foo}`, resize âm, AVIF khi flag tắt…), When `exp_start`, Then mỗi lệnh trả `E_INVALID_ARG` với `path` đúng và không tạo job; schema sinh khớp Rust (`gen-contracts` không diff).
  - Kiểm chứng: TC-UNIT-EXP-001
- **AC-P12-02** (REQ-P12-02) — Given 10 ảnh đang chọn, When `exp_start` rồi chỉnh tiếp ảnh 5 trong khi job chạy, Then lệnh trả ≤ 100 ms, ảnh 5 xuất theo params tại thời điểm bắt đầu, `job://progress` có `kind:'export.batch'` và tần suất ≤ 10/s.
  - Kiểm chứng: TC-INT-EXP-001
- **AC-P12-03** (REQ-P12-03) — Given export 61MP TIFF đang ghi, When kill tiến trình ở 10 thời điểm ngẫu nhiên, Then không tệp nào mang tên cuối bị cắt cụt (mọi tệp tên cuối giải mã hợp lệ); tệp tạm được dọn ở lần khởi động sau.
  - Kiểm chứng: TC-E2E-007, TC-INT-EXP-002
- **AC-P12-04** (REQ-P12-04) — Given 20 ảnh có sidecar, When xuất mọi định dạng, Then hash + mtime ảnh gốc và sidecar không đổi; không `OpenOptions::write(true)` trên đường dẫn nguồn.
  - Kiểm chứng: TC-INT-IO-003, TC-UNIT-IO-003
- **AC-P12-05** (REQ-P12-05, -06) — Given ảnh 24MP, When xuất JPEG (q 60/85/92/100 × 4 subsampling, progressive bật/tắt), TIFF 8/16 × 3 nén, PNG 8/16, Then mọi tệp mở được bằng libjpeg-turbo, libtiff, libpng, Windows Photos (WIC) và giá trị header (bit, subsampling, nén) đúng; ảnh 102MP 16-bit TIFF < 4 GB thành công.
  - Kiểm chứng: TC-INT-IO-009, TC-INT-EXP-003
- **AC-P12-06** (REQ-P12-07) — Given flag `export-avif` bật, When xuất AVIF 8 và 10-bit sRGB/P3, Then tệp mở được bằng libavif/WIC (nếu có AV1 extension) với không gian màu đúng; flag tắt → AVIF không xuất hiện trong UI và bị từ chối ở IPC.
  - Kiểm chứng: TC-INT-EXP-004
- **AC-P12-07** (REQ-P12-08, -09) — Given 4 không gian màu × JPEG/TIFF16/PNG16, When xuất ảnh ColorChecker + gradient, Then ICC nhúng giống byte với ICC của P04, JPEG chia đúng nhiều đoạn APP2 khi > 64 KB (ICC test 100 KB), và ΔE00 mean ≤ 0,5, max ≤ 1,0 so với tham chiếu N18.
  - Kiểm chứng: TC-GOLD-EXP-001, TC-INT-IO-009
- **AC-P12-08** (REQ-P12-10) — Given ảnh nguồn có GPS, MakerNote, serial, thumbnail IFD1, Orientation=6, When xuất với 4 chính sách, Then trường tồn tại đúng bảng `metadata-mapping.md` (đọc lại bằng kamadak-exif và exiftool nếu có trên CI), Orientation=1, kích thước EXIF = kích thước ra.
  - Kiểm chứng: TC-UNIT-EXP-002, TC-INT-IO-009
- **AC-P12-09** (REQ-P12-11) — Given xuất từ thư mục `C:\Users\Hạnh\Ảnh\Khách VIP` trên máy tên `HANH-PC`, When quét byte tệp xuất (mọi chính sách) và log/event của job, Then 0 lần xuất hiện đường dẫn, "Hạnh", "HANH-PC", hay khóa params sidecar.
  - Kiểm chứng: TC-INT-EXP-005
- **AC-P12-10** (REQ-P12-12, -13) — Given bảng 60 trường hợp (6000×4000, 4000×6000, crop lẻ 3001×1999; mọi chế độ; có/không phóng to), When tính và xuất, Then kích thước ra khớp kỳ vọng ±1 px, không phóng to khi `allow_upscale` = false; ảnh lưới sọc tần số cao thu 3× không có moiré vượt ngưỡng (năng lượng alias ≤ 2 % so với tham chiếu Lanczos f64).
  - Kiểm chứng: TC-UNIT-EXP-003, TC-GOLD-EXP-002
- **AC-P12-11** (REQ-P12-14) — Given ảnh biên đen/trắng + chân dung có mask da, When xuất 3 loại × 3 mức sharpen, Then overshoot ΔL* ≤ 3, độ nét biên (MTF50) tăng đơn điệu Thấp < Chuẩn < Cao, vùng da có tăng nét ≤ 30 % vùng khác; `none` bit-identical với pipeline không có N19.
  - Kiểm chứng: TC-GOLD-EXP-003
- **AC-P12-12** (REQ-P12-15) — Given 80 trường hợp mẫu tên (token đủ loại, ký tự cấm, `CON`, tên tiếng Việt NFD, đường dẫn đích 230 ký tự, `{seq:0000}` với 12.000 ảnh), When sinh tên, Then khớp kỳ vọng, đường dẫn ≤ 240 ký tự, NFC, không ký tự cấm; token sai bị từ chối ở kiểm tra.
  - Kiểm chứng: TC-UNIT-IO-002, TC-UNIT-EXP-004
- **AC-P12-13** (REQ-P12-16) — Given thư mục đích đã có `A.jpg`, `A-1.jpg` và 2 ảnh nguồn cùng tên `A`, When xuất với `rename`, `skip`, `ask` (chọn "Ghi đè" + "Áp dụng cho tất cả"), Then lần lượt ra `A-2.jpg`, `A-3.jpg`; bỏ qua 2 ảnh có trong tóm tắt; ghi đè chỉ sau lựa chọn rõ ràng.
  - Kiểm chứng: TC-INT-IO-011, TC-E2E-EXP-001
- **AC-P12-14** (REQ-P12-17) — Given 20 ảnh trong đó 2 hỏng và 1 gây lỗi encode (fault injection), When xuất, Then 17 tệp hợp lệ, `summary.failed` có đúng 3 mục với mã đúng, không tệp tạm còn lại, UI liệt kê lỗi bằng key `common.error.*`.
  - Kiểm chứng: TC-INT-EXP-006
- **AC-P12-15** (REQ-P12-18) — Given ổ đích giả lập còn 50 MB và thư mục chỉ-đọc, When xuất 30 ảnh, Then cảnh báo trước khi bắt đầu (ước tính > trống), khi đầy: tệp tạm bị xóa, job tạm dừng hỏi 1 lần (không 30 lỗi), chọn "Đổi thư mục" tiếp tục đúng; thư mục chỉ-đọc → `E_PERMISSION`.
  - Kiểm chứng: TC-INT-IO-010, TC-INT-EXP-007
- **AC-P12-16** (REQ-P12-19) — Given job 50 ảnh 61MP TIFF đang ở ảnh 7, When `exp_cancel`, Then `job://cancelled` ≤ 2 s, 6 tệp hoàn tất còn nguyên, không tệp tạm, VRAM/RAM về mức trước job ±5 %.
  - Kiểm chứng: TC-INT-EXP-008
- **AC-P12-17** (REQ-P12-20, -21) — Given 100 ảnh 24MP đã áp preset (Tier B; và Tier A), When xuất JPEG q90 2048 px, Then tổng ≤ 6 phút (Tier B) / ≤ 3 phút (Tier A), RAM đỉnh ≤ 2,5 GB; 1 ảnh 61MP TIFF 16-bit full ≤ 8 s Tier B; máy RAM khả dụng < 3 GB chạy 1 encode song song.
  - Kiểm chứng: TC-PERF-EXP-001, TC-PERF-EXP-002
- **AC-P12-18** (REQ-P12-22) — Given 10 ảnh và 5 bộ settings, When xuất 2 lần trên cùng máy và 1 lần trên adapter khác, Then SHA-256 tệp bằng nhau giữa 2 lần cùng máy; khác adapter pixel ±1 LSB và metadata giống byte.
  - Kiểm chứng: TC-GOLD-EXP-004
- **AC-P12-19** (REQ-P12-23) — Given bộ golden G-PYR (P11), When xuất JPEG q92 và TIFF 16 rồi so với preview `settled`, Then SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0 mỗi ảnh.
  - Kiểm chứng: TC-GOLD-EXP-005
- **AC-P12-20** (REQ-P12-24, -27) — Given preset `web`, When chọn rồi xuất, Then tệp JPEG 85, sRGB có ICC, cạnh dài 2048; lưu preset người dùng, khởi động lại, tải lại giống hệt; JSON preset hỏng bị từ chối `E_PRESET_INVALID`; mở lại hộp thoại giữ settings lần trước.
  - Kiểm chứng: TC-UNIT-EXP-005, TC-E2E-EXP-002
- **AC-P12-21** (REQ-P12-25, -26) — Given hộp thoại Xuất với 3 ảnh, When đổi định dạng JPEG→TIFF→PNG và đổi chất lượng, Then control không áp dụng bị ẩn, tên tệp xem trước cập nhật, ước tính cập nhật ≤ 300 ms; sai số dung lượng ước tính trên bộ 30 ảnh trong ±25 % (JPEG) và ±5 % (TIFF không nén).
  - Kiểm chứng: TC-E2E-EXP-003, TC-INT-EXP-009
- **AC-P12-22** (REQ-P12-28) — Given hộp thoại Xuất, When chạy lint `require-help-key` + `no-literal-ui-string`, axe, và thao tác chỉ bằng bàn phím (Tab, mũi tên, Enter, Esc), Then mọi control có 4 trường tooltip (ngắn ≤ 80 ký tự), 0 lỗi axe nghiêm trọng, xuất thành công không dùng chuột.
  - Kiểm chứng: TC-UNIT-UI-003, TC-E2E-EXP-004
- **AC-P12-23** (REQ-P12-29) — Given job 20 ảnh xếp hàng kèm `paramsSnapshot`, When kill app giữa job, sửa sidecar 3 ảnh rồi tiếp tục job, Then 3 ảnh đó xuất theo bản chụp (không theo sidecar mới); `paramsSnapshot` thiếu khóa một ảnh → `E_INVALID_ARG{path}`, không tạo job; không `paramsSnapshot` → hành vi như AC-P12-02.
  - Kiểm chứng: TC-INT-EXP-010 (đề xuất, `paramsSnapshot`)
- **AC-P12-24** (REQ-P12-30) — Given job đang ở ảnh dở, When pause/cancel, Then ngừng nhận ảnh mới, ảnh dở bị hủy và `.literaw-tmp` bị xóa ≤ 2 s; resume xuất lại ảnh dở từ đầu, các ảnh đã xong còn nguyên.
  - Kiểm chứng: TC-INT-EXP-008, TC-INT-EXP-011 (đề xuất, resume)

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| `exp_start` trả về | ≤ 100 ms | integration | TC-INT-EXP-001 |
| 100 × 24MP JPEG q90 2048 px | ≤ 6 phút Tier B (≈ 3,6 s/ảnh); ≤ 3 phút Tier A | e2e bench | TC-PERF-EXP-001 |
| Phân rã/ảnh 24MP Tier B (ước tính) | decode 0,1–0,6 s (F01) + render ≤ 0,9–2,5 s (P11) + encode JPEG 2048 px ≤ 60 ms + metadata/ghi ≤ 50 ms; decode ảnh n+1 chồng với render ảnh n | span | TC-PERF-EXP-001 |
| 61MP TIFF 16-bit full | ≤ 8 s Tier B (render ≤ 2,3–6,5 s + encode TIFF 366 MB ≤ 1,5 s SSD) | bench | TC-PERF-EXP-002 |
| Encode JPEG 24MP full q92 | ≤ 250 ms (4 luồng, theo dải) | criterion | TC-PERF-EXP-003 |
| RAM toàn job | ≤ 2,5 GB (FR-147) | Performance Counter | TC-PERF-EXP-001 |
| Hủy | ≤ 2 s | integration | TC-INT-EXP-008 |
| Màu tệp vs N18 | ΔE00 mean ≤ 0,5 / max ≤ 1,0 | golden | TC-GOLD-EXP-001 |
| Preview vs export | SSIM ≥ 0,98; ΔE00 p95 ≤ 1,0 | golden | TC-GOLD-EXP-005 |
| Kích thước | ±1 px | unit | TC-UNIT-EXP-003 |
| Ước tính dung lượng | ±25 % JPEG/AVIF; ±5 % không nén | integration | TC-INT-EXP-009 |

## 6. UX, i18n, tooltip, hướng dẫn
- Tool-leaf có sẵn (giữ key, sửa nội dung tooltip — Q-P12-06): `export.file.{format,quality,naming}`, `export.size.{resize,sharpen}`, `export.color.space`, `export.meta.copyright` (control chính sách metadata), `export.preset.{web,print}`. `export.watermark.main` không hiển thị ở 1.0 (v1).
- Tool-leaf mới (4 trường): `export.file.{subsampling,progressive,bit_depth,compression,destination,overwrite}`, `export.size.{allow_upscale,dpi,sharpen_amount}`, `export.color.embed_icc`, `export.preset.{zalo,facebook,instagram,save,manage}`, `export.action.{start,cancel}`.
- Chuỗi thường mới: `export.dialog.{title,estimate,first_name_preview,n_images}` (ICU plural), `export.format.{jpeg,tiff,png,avif}`, `export.meta.policy.{all,all_except_gps,copyright_only,none}`, `export.size.mode.{none,long_edge,short_edge,width_height,percent,megapixels}`, `export.sharpen.for.{none,screen,matte,glossy}`, `export.sharpen.amount.{low,standard,high}`, `export.conflict.{title,body,rename,skip,overwrite,apply_all}`, `export.disk.{low_space_warning,full_title,retry,change_folder}`, `export.summary.{done,ok,skipped,failed}` (ICU plural); lỗi dùng `common.error.{disk_full,write_permission,export_failed,raw_decode}` (đã có).
- Hướng dẫn: `10-xu-ly-hang-loat-va-xuat-anh#xuat-anh` (mọi control), `12-cau-hoi-thuong-gap#faq-loi` (lỗi hết đĩa/quyền).
- A11y: hộp thoại là `role="dialog"` `aria-modal`, focus đầu vào định dạng, Esc đóng, Enter xuất; ước tính `aria-live="polite"`; nhóm tùy chọn ẩn theo định dạng không giữ focus.
- Văn phong: xung đột tên "Đã có tệp cùng tên. Bạn muốn làm gì?"; mặc định nút an toàn "Đổi tên".

## 7. Dữ liệu & hợp đồng
- `contracts/export_types.rs` — `ExportSettings` (nguồn sự thật), `Format`, `ResizeSpec`, `SharpenSpec`, `MetadataPolicy`, `Destination`, `Overwrite`, `ExportJobSummary`; trait `Encoder` (hiện thực `RowSink` của P11), `MetadataWriter`, `NameGenerator`; IPC `exp_start`/`exp_cancel`/`exp_estimate`, `exp_preset_*`.
- `contracts/export-settings.schema.json` — phác thảo JSON Schema 2020-12 (sẽ được sinh từ Rust — DEC-012).
- `contracts/export-presets.default.json` — preset dựng sẵn.
- `contracts/filename-template.md` — ngữ pháp token, làm sạch, cắt độ dài, xung đột.
- `contracts/metadata-mapping.md` — bảng trường EXIF/XMP theo chính sách.
- IPC 05_API §10: `exp_start`, `exp_cancel`, `exp_estimate` (P12); `exp_pause`/`exp_resume`/`exp_queue_list` (U08). Mới: `exp_preset_list`, `exp_preset_save`, `exp_preset_delete`, `exp_preview_name`, `exp_resolve_conflict{jobId, choice, applyAll}`. Event: `job://*` (F04) + `exp://conflict{jobId, imageId, candidateName}` và `exp://paused{jobId, reason:'disk'|'permission'|'conflict'}` (mới — Q-P12-08).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P11 (`TileExporter`, `RowSink`, resample N17), P04 (N18, bytes ICC — REQ-P04-21), P01 (EXIF/XMP nguồn, ảnh hỏng), P13 (đọc params sidecar khi xuất từ Thư viện mà không mở session), M04 (mask da cho `skin_protect`, tùy chọn), F04 (`job://*`, lỗi), F05 (i18n/tooltip), U01 (shell, phím tắt), U02 (ảnh đang chọn).
- Rủi ro: `turbojpeg` cần NASM trên MSVC (BOM §16 ghi chú) và có thể trùng DLL libjpeg-turbo với LibRaw route B (F01) → xung đột symbol/phiên bản (Q-P12-07).
- Rủi ro: `little_exif` hỗ trợ ghi TIFF/PNG chưa đầy đủ cho mọi tag → fallback tự viết IFD tối thiểu (BOM #2 "Fallback: tự parse TIFF/IFD tối thiểu").
- Rủi ro: HEIF encode cần HEVC: x265 GPL (cấm), kvazaar BSD nhưng có rủi ro bằng sáng chế HEVC; Windows HEVC encoder là extension trả phí → không thể đảm bảo (Q-P12-01).
- Rủi ro RISK-008: thông lượng NFR-006 trên iGPU — theo dõi ở TC-PERF-EXP-001 trên Iris Xe (báo cáo, không chặn).
- Rủi ro: ICC trên AVIF — `ravif` có thể chỉ ghi nclx; nếu không nhúng ICC được, AVIF chỉ cho sRGB/P3 qua nclx (Q-P12-03).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-P12-01 — HEIF ở 1.0: spec map "HEIF/AVIF Should", FR-140 "WebP/HEIF ở v1", BOM §16 #5 "libheif (HEVC giải mã nhờ OS)". Mã hóa HEVC cần x265 (GPL — cấm) hoặc kvazaar (BSD, rủi ro bằng sáng chế HEVC) hoặc HEVC extension của Windows (trả phí, không phải máy nào cũng có). Đề xuất DEC: **bỏ HEIF khỏi 1.0**, AVIF (ravif, rav1e BSD-2, AV1 miễn phí bản quyền) là định dạng Should sau flag. — Legal + PM — S3
- [ ] Q-P12-02 — WebP: tooltip `export.file.format`/`quality` hiện nhắc WebP, FR-140 đặt WebP ở v1, IMP-IO-007 ghi "JPEG/TIFF/PNG/WebP"; WebP lossy cần libwebp (không có trong BOM §16; crate `image` chỉ có WebP lossless). Đề xuất DEC: WebP sang v1 + thêm libwebp vào BOM khi đó. — Tech Lead + PM — S3
- [ ] Q-P12-03 — AVIF với không gian màu AdobeRGB/Rec.2020: nếu `ravif` không nhúng được ICC, giới hạn AVIF ở sRGB/Display P3 (nclx). Cần spike T-P12-01. — Tech Lead — S3
- [ ] Q-P12-04 — Vị trí resize: 02_PIPELINE §3 đặt resize trong N19 sau N18 (không gian đã mã hóa OETF); spec chọn gộp vào lần resample N17 trong linear (một lần resample, đúng quang học) và chỉ sharpen ở N19. Cần Image Scientist duyệt + cập nhật 02_PIPELINE (liên kết Q-P11-09). — Image Scientist — S3
- [ ] Q-P12-05 — Mẫu tên: BR-018 dùng `{original}`, `{seq:000}`; FR-143 `{original}, {date}, {seq}, {camera}, {preset}`; tooltip `export.file.naming` ghi `{name}_{seq:3}`; TC-UNIT-IO-002 ghi `{name}_{seq}`; US-083 nhắc `{lớp}` (token tự do). Spec theo BR-018 (+ `{rating}`); đề xuất DEC chốt BR-018 và chấp nhận `{name}` là bí danh của `{original}`, `{seq:3}` là bí danh của `{seq:000}`; token tùy biến (`{lớp}`) → v1 (`{text:…}`). — BA + UX — S3
- [ ] Q-P12-06 — Nội dung tooltip có sẵn sai với phạm vi: `export.color.space` nhắc "ProPhoto" (P04 không có đích ProPhoto), `export.file.format` nhắc WebP; cần i18n-translator sửa nội dung (giữ key) trong T-P12-14 — UX xác nhận. — UX — S3
- [ ] Q-P12-07 — Dùng chung DLL libjpeg-turbo giữa LibRaw (F01 route B) và `turbojpeg`: cần thống nhất phiên bản 3.x và cách tải (một DLL) để tránh xung đột; nếu không, link tĩnh libjpeg-turbo vào `turbojpeg` (BSD/IJG cho phép). — Tech Lead — S3
- [ ] Q-P12-08 — Event mới `exp://conflict`, `exp://paused` (namespace `exp://`) vs DEC-030 "mọi tác vụ dài dùng `job://*`": đề xuất DEC cho phép `job://paused{jobId, reason}` + `job://prompt{jobId, kind:'export.conflict', …}` trong namespace `job://` thay vì `exp://`. — Tech Lead — S3
- [ ] Q-P12-09 — Serial thân máy/ống kính và CameraOwnerName (Luật BVDLCN, Q-P01-08): spec bỏ ở mọi chính sách trừ `all`; PM/Legal xác nhận `all_except_gps` (mặc định) cũng bỏ serial. — Legal + PM — S3
- [ ] Q-P12-10 — `export.meta.copyright` đang là control chính sách metadata (giữ/xóa EXIF/GPS) nhưng tên key gợi "bản quyền"; đề xuất CHG cho F05 đổi thành `export.meta.policy` và dành `export.meta.copyright` cho ô nhập chuỗi bản quyền (v1). — UX + i18n — S3
- [ ] Q-P12-11 — Ranh giới P12/U08: P12 sở hữu lõi job (`exp_start/cancel/estimate`, song song, tóm tắt) và hộp thoại xuất cho ảnh đang chọn; U08 sở hữu hàng đợi nhiều job, tạm dừng/tiếp tục, tiếp tục sau crash (IMP-EXP-001 gộp cả hai). Cần Tech Lead xác nhận để 04_SPEC_MAP ghi rõ. — Tech Lead — S3
