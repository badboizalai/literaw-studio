---
id: VER-P12
spec: SPEC-P12
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P12

> Rà soát T-P12-16 trên mã đã tích hợp đến PR #648. Ma trận §1 ghi bằng chứng hoặc hạng mục còn chờ cho cả 24 AC.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P12-01 | REQ-P12-01 | TC-UNIT-EXP-001 | Một phần: 48 ca sai qua bộ parse/validate; 7 ca sai qua IPC giả lập kiểm mã `E_INVALID_ARG` và JSON Pointer, không tạo job. Schema sinh từ Rust khớp bản commit. Hoãn chạy đủ 40 ca sai qua `exp_start` cho đến khi mở rộng kiểm thử IPC | `cargo test -p literaw-io --test export_validate`; [CI test (plain)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413010); [CI contracts](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764412976) |
| AC-P12-02 | REQ-P12-02 | TC-INT-EXP-001 | Một phần: đạt qua IPC giả lập (`mock_app`) và encoder thật (JPEG/PNG/TIFF) với renderer tiêm vào: `exp_start` ≤ 100 ms, chụp params từ phiên mở và sidecar đóng (chỉnh tiếp không ảnh hưởng), `JobKind::{ExportSingle,ExportBatch}`, `job://progress` ≤ 10/s, tóm tắt `ExportJobSummary`. Renderer thật (T-P12-11): DNG tổng hợp giải mã bằng LibRaw, exposure trong sidecar và trong phiên mở làm đổi pixel PNG xuất ra. Chưa thử tệp RAW từ máy ảnh. Mở device GPU từ nhiều luồng cùng lúc không còn làm sập Vulkan loader (`literaw-gpu/tests/concurrent_open.rs`) | `cargo test -p literaw-app --test export_job` |
| AC-P12-03 | REQ-P12-03 | TC-E2E-007, TC-INT-EXP-002 | Một phần: TC-INT-EXP-002 đạt ở lớp `AtomicFile` (Linux + Windows). Phần encoder của TC-E2E-007 đạt trên Linux với TIFF RGB16 61,03 MP (9.536 × 6.400): kill tại 10 checkpoint, 9 lần trước commit không lộ tệp đích, lần sau commit giữ nguyên byte so với bản hoàn chỉnh có EXIF đọc được, quét lần sau dọn đủ 9 tệp tạm. Chưa giải mã pixel TIFF và chưa chạy khôi phục qua ứng dụng | `cargo test -p literaw-io --test export_atomic`; `cargo test -p literaw-testkit --test export_tiff_crash -- --nocapture` |
| AC-P12-04 | REQ-P12-04 | TC-INT-IO-003, TC-UNIT-IO-003 | Một phần: đạt ở lớp ghi (hash + mtime ảnh/sidecar không đổi; nguồn mở chỉ-đọc); còn thiếu phép so hash + mtime trên job thật xuất đủ 20 ảnh ở mọi định dạng | `cargo test -p literaw-io --test export_atomic` |
| AC-P12-05 | REQ-P12-05, -06 | TC-INT-IO-009, TC-INT-EXP-003 | Một phần: phần JPEG của TC-INT-EXP-003 đạt (q 60/85/92/100 × 4 subsampling × progressive, đọc lại bằng libjpeg-turbo; Linux). Phần TIFF/PNG đạt (8/16-bit, TIFF none/LZW/Deflate, đọc lại bằng crate `tiff`/`png`; Linux). Còn thiếu ma trận ảnh 24 MP qua libtiff/libpng/WIC và ghi + đọc lại TIFF 102 MP (test hiện chỉ xác nhận 102 MP nằm dưới ngưỡng 4 GB) | `cargo test -p literaw-io --test encode_jpeg --test encode_tiff_png` |
| AC-P12-06 | REQ-P12-07 | TC-INT-EXP-004 | Một phần: `AvifEncoder` (`ravif` 0.13, sau flag `export-avif`, tắt mặc định) mã hóa 8-bit và 10-bit sRGB hợp lệ (`ftyp`/`ispe`/`av1C`/`mdat`, EXIF đọc lại bằng kamadak-exif, không box `colr` theo CHG-0025, tất định byte); `validate` từ chối AVIF khi flag tắt và từ chối `displayP3`/`adobeRgb`/`rec2020` (`avif_color_space`); UI `FormatSection.svelte` ẩn AVIF khi flag tắt. Chưa gắn vào `ExportEncoder` của `literaw-app` (flag tắt ở 1.0) và chưa đọc thử bằng libavif/WIC | `cargo test -p literaw-io --features export-avif --test encode_avif --test export_validate`; `cargo deny check` |
| AC-P12-07 | REQ-P12-08, -09 | TC-GOLD-EXP-001, TC-INT-IO-009 | Một phần: ICC của P04 (4 không gian) trong JPEG giống byte; ICC 150 KB chia 3 đoạn APP2 ghép lại đúng (TC-INT-EXP-003). TIFF (tag 34675) và PNG (`iCCP`) 8/16 giống byte (TC-INT-IO-009). ΔE00 chưa làm | `cargo test -p literaw-io --test encode_jpeg --test encode_tiff_png` |
| AC-P12-08 | REQ-P12-10 | TC-UNIT-EXP-002, TC-INT-IO-009 | Một phần: TC-UNIT-EXP-002 đạt (blob EXIF/XMP của `MetadataWriter`, 4 chính sách, đọc lại bằng kamadak-exif; bảng Rust khớp `metadata-mapping.md` §1–§2). TC-INT-IO-009: EXIF/XMP trong TIFF/PNG thật khớp JPEG theo chính sách (đọc bằng kamadak-exif). Đối chiếu exiftool chưa làm | `cargo test -p literaw-io --test export_metadata --test encode_tiff_png` |
| AC-P12-09 | REQ-P12-11 | TC-INT-EXP-005 | Một phần: TC-INT-EXP-005 đạt ở blob EXIF/XMP cho 4 chính sách (bộ `export_metadata` đạt 9/9 trên WSL). TC-INT-EXP-006 kiểm event của job IPC giả lập, không thấy tên thư mục hoặc tên tệp mẫu. Hoãn quét toàn bộ tệp xuất và log/event của job thật với fixture riêng tư | `cargo test -p literaw-io --test export_metadata`; [CI test (plain)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413010); [CI contracts](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764412976) |
| AC-P12-10 | REQ-P12-12, -13 | TC-UNIT-EXP-003, TC-GOLD-EXP-002 | Một phần: TC-UNIT-EXP-003 đạt (bảng 65 dòng + 3 proptest); TC-GOLD-EXP-002 đạt trên lưới sọc tổng hợp thu 3× (CPU + `TileExporter` trên llvmpipe): alias ≤ 0,007 %. Renderer thật áp dụng kích thước đích vào `GeomMap` của N17. Kiểm toàn bộ bảng qua đường xuất thật và xử lý thu nhỏ lớn còn chờ (§6) | `cargo test -p literaw-io --test export_size_table`; `cargo test -p literaw-testkit --test export_sharpen` |
| AC-P12-11 | REQ-P12-14 | TC-GOLD-EXP-003 | Đạt trên ảnh **tổng hợp** (3 loại × 3 mức, CPU): overshoot 2,784 ΔL*, MTF50 tăng đơn điệu, da/ngoài da = 0,300; `none` giống từng bit; GPU (llvmpipe) vs CPU ΔE00 p95 < 0,001, max 0,29 (8-bit). Chưa làm: chân dung thật với mask M04, GPU thật | `cargo test -p literaw-testkit --test export_sharpen`; `cargo test -p literaw-core --test output_sharpen` |
| AC-P12-12 | REQ-P12-15 | TC-UNIT-IO-002, TC-UNIT-EXP-004 | Đạt ở `literaw-io` (bảng > 80 trường hợp, giới hạn 240 đơn vị UTF-16, NFC); chạy trên Linux | `cargo test -p literaw-io --test export_naming` |
| AC-P12-13 | REQ-P12-16 | TC-INT-IO-011, TC-E2E-EXP-001 | Một phần: TC-INT-IO-011 đạt ở lớp đặt tên và ở job qua IPC giả lập (`ask` tạm dừng, `exp_pending_prompt`, `exp_resolve_conflict` từng ảnh/tất cả; ghi đè chỉ sau lựa chọn, không thay ảnh nguồn). TC-E2E-EXP-001 chưa làm; chưa có UI nghe `job://paused` | `cargo test -p literaw-io --test export_naming`; `cargo test -p literaw-app --test export_pause` |
| AC-P12-14 | REQ-P12-17 | TC-INT-EXP-006 | Một phần: đạt ở mức lõi job + IPC (`mock_app`): 20 ảnh (2 lỗi decode + 1 lỗi encode → 17 tệp hợp lệ, `summary.failed` đúng 3 mục, 0 tệp tạm) và qua `exp_start` (lỗi decode/render + `Skip` + TIFF 16-bit, không rò đường dẫn). Renderer thật: tệp mất → `E_NOT_FOUND`, tệp hỏng → `E_DECODE_CORRUPT`, chỉnh sửa chưa hỗ trợ → `E_INVALID_ARG`, ảnh còn lại vẫn xuất. Còn thiếu kiểm UI hiển thị lỗi theo `common.error.*` khi job thật kết thúc | `cargo test -p literaw-app --test export_job` |
| AC-P12-15 | REQ-P12-18 | TC-INT-IO-010, TC-INT-EXP-007 | Một phần: đạt ở job qua IPC giả lập với 30 ảnh: hết đĩa (lỗi tiêm vào renderer) dừng hỏi 1 lần, 0 tệp tạm, "Đổi thư mục" ra đủ 30 ảnh; thư mục chỉ-đọc thật (Linux) → `permission`, "Thử lại" ra đủ 30 ảnh. Cảnh báo < ước tính × 1,2 đạt ở hàm `low_space` (50 MB giả lập) và ở hộp thoại (jsdom). Chưa làm: ổ đầy thật, Windows (ACL, `GetDiskFreeSpaceExW`), renderer thật và UI nghe `job://paused` | `cargo test -p literaw-app --test export_pause`; `vitest run tests/export` |
| AC-P12-16 | REQ-P12-19 | TC-INT-EXP-008 | Một phần: đạt ở mức lõi job + IPC `exp_cancel` (50 ảnh + 3 ảnh qua IPC: hủy tại ảnh dở, `job://cancelled` ≤ 2 s, giữ đủ tệp đã commit, xóa sạch `.literaw-tmp`). Ảnh 61MP TIFF thật và đo VRAM/RAM về ±5 % chờ T-P12-15 | `cargo test -p literaw-app --test export_job` |
| AC-P12-17 | REQ-P12-20, -21 | TC-PERF-EXP-001, TC-PERF-EXP-002 | Hoãn đo 100 ảnh 24 MP và TIFF 61 MP đến khi có máy GPU Tier A/B. Các số đo llvmpipe trên DNG tổng hợp ở §2 và §6 chỉ dùng tham khảo; còn thiếu đỉnh RAM của job đầy đủ. Giới hạn encode theo RAM có test ở lõi job với renderer tiêm vào | `cargo test -p literaw-app --test export_job` (giới hạn song song); [phần còn lại của T-P12-15](https://github.com/badboizalai/literaw-studio/pull/645) |
| AC-P12-18 | REQ-P12-22 | TC-GOLD-EXP-004 | Một phần: Chạy lại trên WSL: 50/50 cặp tệp giống từng byte trên llvmpipe (LLVM 22.1.2, 256 bits; 10 ảnh tổng hợp × 5 cấu hình, JPEG/TIFF16/PNG16, ICC + EXIF/XMP, tạo executor/cache mới mỗi lượt). Hai job CI báo PASS trong 0,030 s và 0,101 s; nhánh render có chờ 1 s, nên CI chưa xác nhận phép so sánh. Hoãn kiểm pixel ±1 LSB và metadata trên adapter thứ hai đến khi có GPU | `cargo test -p literaw-testkit --test export_determinism -- --nocapture`; [CI test (plain)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413010); [CI test (coverage)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413066) |
| AC-P12-19 | REQ-P12-23 | TC-GOLD-EXP-005 | Hoãn so sánh JPEG q92/TIFF16 với preview settled đến khi có bộ G-PYR chạy qua codec với phép đo SSIM/ΔE00. G-PYR hiện kiểm các hàng render trực tiếp và còn đánh dấu ca `pyr-06` sai khác dehaze | [phần còn lại của T-P12-15](https://github.com/badboizalai/literaw-studio/pull/645) |
| AC-P12-20 | REQ-P12-24, -27 | TC-UNIT-EXP-005, TC-E2E-EXP-002 | Một phần: TC-UNIT-EXP-005 đạt (10 test: built-in 5 preset, CRUD, ghi nguyên tử, `E_PRESET_INVALID`, id an toàn, migration `strip_gps`, settings lần cuối); TC-E2E-EXP-002 chưa làm | `cargo test -p literaw-app --test export_presets` |
| AC-P12-21 | REQ-P12-25, -26 | TC-E2E-EXP-003, TC-INT-EXP-009 | Một phần: TC-INT-EXP-009 đạt trên 30 ảnh **tổng hợp** (repo chưa có ảnh thật). TC-E2E-EXP-003 đạt ở mức component (jsdom, IPC giả): ẩn/hiện control, tên xem trước và ước tính cập nhật ≤ 300 ms. Chưa làm: ảnh thật qua pipeline có N19, chạy trong WebView | `cargo test -p literaw-app --test export_estimate`; `vitest run tests/export` |
| AC-P12-22 | REQ-P12-28 | TC-UNIT-UI-003, TC-E2E-EXP-004 | Một phần: lint `require-help-key` + `no-literal-ui-string` sạch; TC-E2E-EXP-004 đạt ở mức component (jsdom, callback xuất giả): chỉ bàn phím, 4 trường tooltip vi+en ≤ 80 ký tự, axe 0 serious/critical (không gồm tương phản màu). Shell mở hộp thoại bằng Ctrl+E; nút Xuất bị vô hiệu vì shell chưa truyền `onstart`. Hoãn xuất chỉ bằng bàn phím và chạy axe trong WebView đến khi nối `exp_start` với hộp thoại | `pnpm lint`; `vitest run tests/export`; [CI web](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413007) |
| AC-P12-23 | REQ-P12-29 | TC-INT-EXP-010 (đề xuất) | Một phần: đạt ở lõi job + IPC giả lập (`mock_app`) với encoder PNG thật và renderer tiêm vào: `exp_start` từ chối thiếu khóa hoặc params sai bằng `E_INVALID_ARG{path}` và không tạo job; tiến trình con `exit(42)` giữa job 20 ảnh rồi sửa 3 sidecar + mở phiên chỉnh khác trước khi chạy lại `exp_start{paramsSnapshot}` → 19 ảnh còn lại xuất theo bản chụp, giữ nguyên ảnh đã commit, dọn tệp tạm. Renderer Develop đã nối qua T-P12-11; ca phục hồi hiện dùng renderer tiêm vào. Khôi phục tự động từ hàng đợi bền `queue.json` thuộc T-U08-13 | `cargo test -p literaw-app --test export_job` |
| AC-P12-24 | REQ-P12-30 | TC-INT-EXP-008, TC-INT-EXP-011 (đề xuất) | Một phần: đạt ở lõi job + IPC giả lập với encoder PNG thật và renderer tiêm vào: tạm dừng do đĩa (`JobPauseReason::Disk`) và tạm dừng người dùng (`ExportPause`, cả RAM thấp và RAM cao) hủy ảnh dở + luồng decode đặt trước và xóa sạch `.literaw-tmp` ≤ 2 s, giữ ảnh đã commit, tiếp tục xuất lại từ decode; hủy khi đang tạm dừng kết thúc ≤ 2 s. Lệnh `exp_pause`/`exp_resume` thuộc T-U08-13; chưa chạy với renderer Develop thật | `cargo test -p literaw-app --test export_job` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-EXP-001…005, TC-INT-EXP-001…011, TC-GOLD-EXP-001…005, TC-PERF-EXP-001…003, TC-E2E-EXP-001…004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-P12-01: encode JPEG 24MP q92 4:4:4 | (tham khảo; ≤ 250 ms) | median 97,3 ms (5 lần: 99,6 / 111,1 / 97,3 / 97,2 / 96,9), ra 17,0 MB | Host Windows dev (không phải Tier B) | Tham khảo |
| `exp_start` trả về | ≤ 100 ms | | | |
| 100 × 24MP JPEG q90 2048 px | ≤ 6 phút Tier B / ≤ 3 phút Tier A | Chưa đo job thật | | |
| 61MP TIFF 16-bit full | ≤ 8 s Tier B | Chưa đo job thật | | |
| Encode JPEG 24MP full q92 | ≤ 250 ms | TC-PERF-EXP-003: 887 ms (criterion, 4:4:4, Huffman tối ưu; libjpeg-turbo build **không SIMD** vì thiếu NASM) | WSL2 dev, 32 luồng (encode 1 luồng) | **Không** (đo lại khi có NASM) |
| RAM đỉnh toàn job | ≤ 2,5 GB | 922 MB (VmHWM cả tiến trình, 1 ảnh DNG tổng hợp 6000×4000, params mặc định + exposure, PNG 8-bit; 2400×1600: 574–627 MB). Chưa đo 61MP, batch, hay khi bật Highlights/Shadows (thêm một lượt toàn ảnh) | WSL2 dev, llvmpipe, build dev | Chưa kết luận |
| Hủy | ≤ 2 s | | | |
| Ước tính dung lượng | ±25 % JPEG/AVIF; ±5 % không nén | TC-INT-EXP-009: JPEG q60/80/92 lệch từ 0 % đến +21,7 %; TIFF không nén < 0,1 % (30 ảnh tổng hợp 2304 × 1536, mẫu L3 288 × 192, chưa có EXIF/ICC/sharpen) | WSL2 dev | Đạt trên ảnh tổng hợp; ảnh thật chưa đo |

### Spike T-P12-01 (`spikes/p12-encoders`, chạy lại: `run-windows.cmd`) — đề xuất xử lý: CHG-0025
| Kịch bản | Kết quả |
|---|---|
| Một bản libjpeg-turbo (DEC-051) | vcpkg 3.2.1. `dumpbin /dependents`: exe → `libraw.dll` + `turbojpeg.dll`; `libraw.dll` → `jpeg62.dll`, `libz.dll`; `turbojpeg.dll` → `spng.dll` (không nạp `jpeg62.dll`). Cùng phiên bản, **hai DLL** |
| Build `turbojpeg` MSVC | Đạt với DLL dựng sẵn từ vcpkg (`TURBOJPEG_SOURCE=explicit`); vcpkg dùng NASM 3.01 riêng. Build vendored từ `turbojpeg-sys` chưa thử (host không có NASM trên PATH) |
| AVIF 8/10-bit sRGB | Mã hóa được (320×200); **không có box `colr`** (sRGB ngầm định) |
| AVIF Display P3 / ICC | **Không đạt**: `ravif` 0.13.0 không có API primaries/ICC. Đọc bằng libavif: chưa chạy (chỉ quét box) |
| `little_exif` → TIFF 16-bit | Đạt: kamadak-exif đọc 5/5 tag (ExifIFD + GPS), pixel và ICC (34675) giữ nguyên. Phải nạp `Metadata::new_from_path` trước |
| `little_exif` → PNG 16-bit | **Không đạt**: ghi `zTXt` "Raw profile type exif", không phải `eXIf`; kamadak-exif không thấy EXIF |
| `cargo deny check` (crate spike) | licenses/bans/sources ok; **advisories FAIL**: `quick-xml` 0.37.5 (RUSTSEC-2026-0194, -0195) qua `little_exif` |

## 3. Golden/Ảnh
| Bộ | Tiêu chí | Kết quả |
|---|---|---|
| ICC nhúng (4 không gian × JPEG/TIFF16/PNG16) | byte giống ICC P04; ΔE00 mean ≤ 0,5, max ≤ 1,0 vs N18 | |
| Resize alias (lưới sọc, thu 3×) | năng lượng alias ≤ 2 % | CPU ≤ 0,007 %, GPU ≤ 0,006 % (bilinear: 98–100 %) |
| Sharpen 3 loại × 3 mức | overshoot ΔL* ≤ 3; MTF50 đơn điệu; da ≤ 30 % | 2,784; đơn điệu (gốc 0,187; Screen 0,195/0,209/0,230; Matte 0,225/0,251/0,300; Glossy 0,213/0,238/0,264 cy/px); 30,0 % |
| Tất định | SHA-256 bằng nhau cùng máy; ±1 LSB khác adapter | 50/50 cặp tệp cùng adapter giống từng byte; chưa đo khác adapter |
| Preview ≈ export (G-PYR) | SSIM ≥ 0,98; ΔE00 p95 ≤ 1,0 | |

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key `export.*` mới (spec §6; chuỗi thường nằm ở `common.export.*` vì schema locale chỉ cho tool-leaf ngoài `common`)  - [x] tooltip 4 trường, ngắn ≤ 80 ký tự  - [x] guide `10-xu-ly-hang-loat-va-xuat-anh#xuat-anh`  - [x] axe 0 serious/critical, chỉ bàn phím (jsdom; WebView và xuất qua UI còn chờ, xem AC-P12-22)

## 5. Hiến chương / License / Riêng tư
- [ ] Điều 1.1, 1.4, 2.1, 2.2, 3, 4, 9, 12.1, 13
- [x] `cargo deny check` đạt cả bốn nhóm (advisories, bans, licenses, sources). DEC-047: bộ định dạng 1.0 gồm JPEG/TIFF/PNG; AVIF sRGB sau cờ `export-avif` tắt mặc định theo CHG-0025/DEC-053 và BOM §16. HEIF ngoài 1.0; WebP hoãn v1.x. BOM ghi libjpeg-turbo theo BSD/IJG/Zlib, ravif theo BSD-3-Clause và rav1e theo BSD-2-Clause.
- [ ] DEC-051: spike Windows ghi nhận `jpeg62.dll` và `turbojpeg.dll` cùng phiên bản 3.2.1, có `spng.dll`. Manifest `literaw-io` dùng tính năng `cmake` của `turbojpeg`; nguồn vendored của `turbojpeg-sys` 1.2.0 ghi phiên bản libjpeg-turbo 3.1.0. Còn chờ đối chiếu build MSVC thực tế và payload D01/D07 với phiên bản ghim và `THIRD_PARTY_NOTICES` của đúng bản phát hành, gồm ravif/rav1e nếu bật.
- [x] Q-P12-09: `MetadataSpec::default()` chọn `allExceptGps`. `fields_follow_policy_table` đọc lại EXIF và xác nhận BodySerialNumber, LensSerialNumber, CameraOwnerName và ImageUniqueID chỉ có ở `all`. Legal còn chờ ký xác nhận.
- [ ] Quét đầu cuối đường dẫn/tên máy/tên người dùng trong tệp xuất, log và event của job thật (AC-P12-09).

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P12-01…11 đã đóng ở CHG-0021 (spec §9). Hạng mục còn phải đo/xác nhận:
  - DEC-046: `develop.rs` áp kích thước đích vào `GeomMap`; `TileExporter` resample Lanczos-3 trong N17 trên dữ liệu tuyến tính, sau đó chạy N18 rồi sharpen đầu ra ở N19. Image Scientist còn chờ ký duyệt thứ tự này và xem giới hạn khi thu nhỏ lớn ở dưới.
  - Chốt rà soát sau khi CI chạy TC-GOLD-EXP-004 với adapter thực sự và in số cặp tệp đã so sánh. Các phần còn thiếu của T-P12-15 vẫn mở.
  - Đồng bộ tài liệu (đợt sau): `02_IMAGE_PIPELINE` §3 (resize N17), `04_SPEC_MAP` (ranh giới P12/U08 — DEC-050), `05_API_CONTRACTS` §10 (`exp_pending_prompt`, `exp_resolve_conflict`, `exp_resume_after_error`, `exp_preset_*`, `exp_preview_name`).
  - T-P12-10: N17 (`TileExporter`) chỉ có Lanczos-3 với bán kính kẹp 12 px, nên thu nhỏ > 4× chưa khử alias đủ (AC-P12-10 mới đo ở 3×). `ExportRender` chưa có trường `resample` như contract P11; `choose_export_resample` trả Mitchell khi > 8× nhưng chưa nơi nào dùng. Cần sửa `export/` (P11) và `warp.wgsl` (P10), ngoài `Files` của task.
  - T-P12-10: kẹp overshoot dùng 0,024 Oklab L thay vì 0,03 của plan §2.4, vì 116 × 0,03 = 3,48 ΔL* vượt giới hạn 3 của REQ-P12-14. Cần sửa plan.
  - T-P12-10: đích `IccLut` được N19 xem như sRGB khi đổi sang Oklab (gần đúng); chưa có test với profile ICC tùy ý.
  - T-P12-11: `exp_start` dùng renderer thật (`crates/literaw-app/src/export/develop.rs`): LibRaw → N04 toàn ảnh một lần → `DevelopTileSource` (cùng bộ thực thi với preview) → N17/N18/N19 của `TileExporter` → encoder. Còn lại:
    - Từ chối từng ảnh bằng `E_INVALID_ARG` khi bộ thực thi chưa chạy được chỉnh sửa: heal, mask, retouch, effects, presence (texture/clarity/dehaze), film sim/LUT, WB auto, profile khác ma trận camera, denoise AI. Vignette của profile ống kính đã được áp từ T-P10-20. `FailedItem` chỉ có `code`, nên tên chỉnh sửa mới nằm trong log; muốn UI hiện được cần CHG cho contract.
    - Export ước lượng `NoiseModel` và khử nhiễu màu mặc định (`denoise.chroma = 25`); preview chưa làm (P11 §6.1), nên hai ảnh lệch nhau ở phần nhiễu.
    - Chậm: 24MP ≈ 80 s mỗi ảnh (llvmpipe, build dev), gần hết ở phần render tile; NFR-006/007 chờ T-P11-21. Ước lượng nhiễu (≈ 2,2 s ở 24MP, build dev) không kiểm tra hủy, nên hủy ≤ 2 s ở 61MP chưa chắc đạt.
    - EXIF chỉ đọc được từ RAW dạng TIFF; CR3/RAF xuất ra không có EXIF nguồn. JPEG/TIFF nguồn báo lỗi, như khi mở ảnh.
  - T-P12-12: ảnh dừng vì hết đĩa/không quyền được xuất lại sau khi trả lời nên không nằm trong `summary.failed`; mã lỗi thể hiện qua `reason` + `imageId` của `exp_pending_prompt` (cách hiểu "đánh dấu ảnh" của REQ-P12-18, cần người duyệt xác nhận). `lowSpace` là trường thêm vào kết quả `exp_estimate`; khi xuất cạnh ảnh gốc chỉ xét ổ của ảnh đầu tiên. Chưa code sản phẩm nào nạp `EstimateSamples` hay mở `ConflictDialog`.
  - T-P12-CHG8-01: `exp_start` nhận `paramsSnapshot?` (IPC `0.48.0`) và `ExportPause` cung cấp điểm dừng/tiếp tục nội bộ cho hàng đợi U08; hàng đợi của T-U08-13 dùng `ExportPause` và truyền bản chụp tham số thẳng trong tiến trình; UI chưa gọi `paramsSnapshot`.

  - T-P12-15: `literaw-testkit` là crate golden hiện hành. Để đo ΔE từ tệp và so G-PYR qua codec, cần cho phép khai báo dev-dependency đọc codec/ICC trong manifest crate. App đã gắn renderer Develop; shell chưa truyền callback xuất và chưa mở `ConflictDialog`. Đo job thật, E2E preset/xung đột và khôi phục trong app còn chờ tích hợp, gồm hàng đợi bền T-U08-13.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Image Scientist: ___  Legal: ___  PM: ___
