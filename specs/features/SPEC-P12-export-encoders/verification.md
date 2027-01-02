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
| AC-P12-17 | REQ-P12-20, -21 | TC-PERF-EXP-001, TC-PERF-EXP-002 | Một phần (T-P12-15 phần 1 & 2): đã đo luồng xuất thật (`exp_start`, bản release) trên máy Windows M-A (RTX 5070 Ti Tier A, AMD Radeon iGPU Tier C, WARP) với RAW tổng hợp Bayer 24/61 MP và X-Trans 40/61 MP (§2.1). Sau khi chuyển N04, N04N (theo dải tile) và N05..N13 (kèm lưới bilateral/clarity toàn khung theo tile) sang GPU qua `DevelopGpu` dùng chung (có lùi CPU khi không GPU/mất thiết bị/vượt giới hạn), 24 MP JPEG warm trên RTX 5070 Ti giảm **82,47 s → 8,53 s → 1,39 s** DX12 (**1,30 s** Vulkan), 61 MP Bayer TIFF16 warm giảm **197,92 s → 22,41 s → 2,95 s** DX12 (**2,86 s** Vulkan), X-Trans 61 MP TIFF16 giảm **31,10 s → 3,79 s** trên Vulkan; RAM đỉnh 24/61 MP giảm xuống **1.092 / 2.268 MiB** (đạt ≤ 2,5 GB). **Mục tiêu còn chưa đạt:** (1) AC-P11-16 render dGPU ≤ 0,9 / 2,3 s (thực đo render-only 1,21 / 2,63 s DX12; 1,12 / 2,55 s Vulkan); (2) X-Trans trên DX12 vẫn lùi N04 về CPU (10,64 s 40 MP / 15,30 s 61 MP) do lỗi biên dịch pipeline `mk_green_refine` trên DX12 (Vulkan chạy GPU bình thường); (3) chưa đo Tier B, Iris Xe và bộ ảnh RAW nén từ máy ảnh thật. Giới hạn encode theo RAM có test ở lõi job với renderer tiêm vào | `cargo test -p literaw-app --test export_job`; `cargo test -p literaw-core --test develop_chain`; Windows release: `open_image_ipc -- --ignored --exact --nocapture speed::report` (§2.1); [phần còn lại của T-P12-15](https://github.com/badboizalai/literaw-studio/pull/645) |
| AC-P12-18 | REQ-P12-22 | TC-GOLD-EXP-004 | Một phần: Chạy lại trên WSL: 50/50 cặp tệp giống từng byte trên llvmpipe (LLVM 22.1.2, 256 bits; 10 ảnh tổng hợp × 5 cấu hình, JPEG/TIFF16/PNG16, ICC + EXIF/XMP, tạo executor/cache mới mỗi lượt). Hai job CI báo PASS trong 0,030 s và 0,101 s; nhánh render có chờ 1 s, nên CI chưa xác nhận phép so sánh. Hoãn kiểm pixel ±1 LSB và metadata trên adapter thứ hai đến khi có GPU | `cargo test -p literaw-testkit --test export_determinism -- --nocapture`; [CI test (plain)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413010); [CI test (coverage)](https://github.com/badboizalai/literaw-studio/actions/runs/52897584002/job/163764413066) |
| AC-P12-19 | REQ-P12-23 | TC-GOLD-EXP-005 | Một phần (PR #762, Vulkan llvmpipe): kiểm tra xuất tile qua `DevelopGpu` giữ bảng DCP, tọa độ grain/vignette và parity da, mask, heal. `develop_chain` đạt 33/33, `retouch_skin_node` đạt 5/5, `tile_export` đạt 8/8. Hoãn so sánh JPEG q92/TIFF16 với preview settled đến khi có bộ G-PYR chạy qua codec với phép đo SSIM/ΔE00. G-PYR hiện kiểm các hàng render trực tiếp và còn đánh dấu ca `pyr-06` sai khác dehaze | [phần còn lại của T-P12-15](https://github.com/badboizalai/literaw-studio/pull/645) |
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
| 100 × 24MP JPEG q90 2048 px (NFR-006) | ≤ 6 phút Tier B / ≤ 3 phút Tier A (≤ 1,80 s/ảnh) | 1 ảnh warm (phần 2): **1,39 s** RTX 5070 Ti DX12 (**1,30 s** Vulkan; trước phần 2: 8,53 s, trước phần 1: 82,47 s), **5,00 s** AMD iGPU DX12, **7,92 s** WARP. Ngoại suy 100 ảnh ≈ **2,3 phút** (DX12) / **2,2 phút** (Vulkan) trên Tier A với DNG không nén (§2.1) | Windows M-A (Ryzen 9 9950X3D, RTX 5070 Ti / AMD iGPU / WARP), release, DNG tổng hợp | **Đạt Tier A trên DNG tổng hợp** (chưa đo Tier B và RAW nén thật; **chưa đạt** ngưỡng render ≤ 0,9 s của P11) |
| 61MP TIFF 16-bit full (NFR-007) | ≤ 8 s Tier B | 1 ảnh warm (phần 2): **2,95 s** Bayer DX12 / **2,86 s** Bayer Vulkan / **3,79 s** X-Trans Vulkan / **15,30 s** X-Trans DX12 *(N04 lùi CPU)* trên RTX 5070 Ti; **14,12 s** Bayer AMD iGPU DX12; **28,79 s** Bayer WARP (trước phần 2: 22,41 s; trước phần 1: 197,92 s) (§2.1) | Windows M-A, release, DNG tổng hợp | **Đạt ≤ 8 s trên Tier A** (Bayer DX12/Vulkan và X-Trans Vulkan); **chưa đạt** X-Trans DX12 (15,30 s), Tier B chưa đo, và **chưa đạt** ngưỡng render ≤ 2,3 s dGPU của P11 |
| Encode JPEG 24MP full q92 | ≤ 250 ms | TC-PERF-EXP-003: 887 ms (criterion, 4:4:4, Huffman tối ưu; libjpeg-turbo build **không SIMD** vì thiếu NASM). Trong job thật 2048 px Windows: `export.finalize` = **78–94 ms** | WSL2 dev (criterion) / Windows M-A (job thật) | **Không** ở full 24MP WSL (chờ NASM); đạt ở 2048 px Windows |
| RAM đỉnh toàn job | ≤ 2,5 GB | Windows release (phần 2, 1 ảnh, chỉnh sửa thông thường): **1.092 MiB** (24MP JPEG DX12; Vulkan **1.044 MiB**, AMD iGPU **1.138 MiB**), **1.535 / 1.527 MiB** (40MP X-Trans JPEG/TIFF16 Vulkan), **2.268 MiB** (61MP Bayer TIFF16 DX12; Vulkan **2.267 MiB**, AMD iGPU **2.412 MiB**), **2.295 MiB** (61MP X-Trans TIFF16 Vulkan); khi N04 lùi CPU: **3.062–3.723 MiB** (X-Trans 40/61MP DX12) và **3.951 MiB** (61MP WARP) (§2.1) | Windows M-A, release, DNG tổng hợp | **Đạt** ở 24/40/61MP chạy GPU (DX12 Bayer, Vulkan Bayer/X-Trans, AMD iGPU); **vượt** khi N04 lùi CPU (X-Trans DX12, 61MP WARP) |
| Hủy | ≤ 2 s | | | |
| Ước tính dung lượng | ±25 % JPEG/AVIF; ±5 % không nén | TC-INT-EXP-009: JPEG q60/80/92 lệch từ 0 % đến +21,7 %; TIFF không nén < 0,1 % (30 ảnh tổng hợp 2304 × 1536, mẫu L3 288 × 192, chưa có EXIF/ICC/sharpen) | WSL2 dev | Đạt trên ảnh tổng hợp; ảnh thật chưa đo |

### 2.1 Đo tốc độ xuất thật trên GPU Windows (T-P12-15, 2027-01-01 / 2027-01-02)

Máy M-A: Windows host, Ryzen 9 9950X3D, RTX 5070 Ti (`10de:2c05:0`, Tier A), AMD Radeon iGPU (`1002:13c0:0`, Tier C), WARP (`warp`, Tier C). Build `--release` (`open_image_ipc --ignored --exact --nocapture speed::report`), mỗi kịch bản chạy tiến trình riêng với DNG không nén tổng hợp (Bayer 24 MP `6000×4000`, X-Trans 40 MP `7728×5152`, Bayer/X-Trans 61 MP `9504×6336`; RAW máy ảnh thật sẽ cộng thêm thời gian giải nén ở `decode`), chỉnh sửa thông thường (`exposure +0,3`, `contrast +15`, `highlights -30`, `shadows +25`, `clarity +10`, `vibrance +15`, kèm `hl_reconstruct=opposed` và `denoise.chroma=25` mặc định). Toàn bộ test parity/golden giữ nguyên ngưỡng và đều xanh.

**Phần 1 (PR #732, 2027-01-01 — loại lặp CPU, song song hóa CPU):**
1. `DevelopTileSource` (`graph/develop.rs`): hiện thực hóa `ExportSource::Raw` toàn khung 1 lần khi `hl_reconstruct=opposed`; chạy `N04N` toàn khung 1 lần thay vì lặp mỗi tile; dùng chung bước chuẩn bị N07→N10 và bỏ mảng `done` thừa.
2. Song song hóa CPU với kết quả tất định: `N04N` stream + rayon, `Markesteijn` theo batch tile + vòng finalize toàn khung, `N10D`/`N11`/`N12`.
3. Biên dịch pipeline GPU khi dùng lần đầu và khởi động GPU song song với decode.

**Phần 2 (2027-01-02, commit `d61b67c0` — chuyển N04, N05..N13 và N04N của export sang GPU qua `DevelopGpu` dùng chung, giữ đường CPU dự phòng):**
- **Mốc đo lại trước phần 2** (commit `db20df17` trên RTX 5070 Ti DX12): Bayer 24 MP JPEG warm **7,03 s** (N04 2,43 s, N04N 1,18 s, N05–N11 3,19 s; RAM đỉnh 1.733 MiB); Bayer 61 MP TIFF16 warm **18,34 s** (N04 6,39 s, N04N 3,52 s, N05–N11 7,89 s; RAM đỉnh 4.119 MiB).
1. **N04 GPU (`6df76ed8`):** `DevelopGpu::demosaic_l0` dùng `Normalize`/`Rcd`/`Hq`/`Markesteijn` có readback hai bộ đệm, song song hóa `normalize_cpu` + `opposed::apply`; tự lùi CPU khi không có GPU, WARP, có N02 vignette, mất thiết bị hoặc lỗi shader. Parity GPU vs CPU đạt ngưỡng (Bayer & X-Trans trong `develop_chain`).
2. **N05..N13 GPU (`0852eb9e`):** `DevelopExecutor::gpu_working` dùng chung giữa preview và export; `DevelopGpu::prepare_export_grids` dựng lưới bilateral N08 và clarity N10 toàn khung theo tile trên GPU rồi `encode_export_tile` chạy thẳng N05..N13 vào `CommandEncoder` của `TileExporter` (không readback giữa N13 và N17). Tile vs toàn khung khớp **0 LSB / ΔE00 0,0000** ở 16-bit; GPU vs CPU đạt **ΔE00 p95 = 0,1058, max = 0,2569, SSIM = 0,999962**; mất thiết bị lùi CPU khớp từng bit.
3. **N04N GPU (`d61b67c0`):** `DevelopGpu::denoise_tiled` chạy `AtrousDenoise::encode` theo dải ngang có halo và ghi tại chỗ vào L0 (không cấp thêm bản sao RGB toàn khung trên RAM), lùi CPU khi vượt giới hạn hoặc mất thiết bị. Parity 16-bit GPU vs CPU đạt **ΔE00 p95 = 0,0489**.

**Bảng Trước / Sau (`exp_start` → `job://done`, 1 ảnh, release):**

| Kịch bản | Adapter (Backend) | Gốc (cold) | Sau P1 (warm) | Sau P2 (cold / warm) | RAM đỉnh (Sau P1 → Sau P2) | Tăng tốc (P2 warm vs P1 warm) |
|---|---|---|---|---|---|---|
| Bayer 24 MP → JPEG q90 2048 px | RTX 5070 Ti (DX12) | 82,47 s | 8,53 s *(7,03 s ở `db20df17`)* | 5,96 s / **1,39 s** | 1.637 → **1.092 MiB** | **6,1×** *(59,3× vs gốc)* |
| Bayer 24 MP → JPEG q90 2048 px | RTX 5070 Ti (Vulkan) | — | 8,58 s | 2,70 s / **1,30 s** | 1.768 → **1.044 MiB** | **6,6×** |
| Bayer 24 MP → JPEG q90 2048 px | AMD Radeon iGPU (DX12) | — | 6,71 s | 9,17 s / **5,00 s** | 1.742 → **1.138 MiB** | **1,3×** |
| Bayer 24 MP → JPEG q90 2048 px | WARP (Warp, N04..N13 CPU) | — | 10,74 s | 19,94 s / **7,92 s** | 1.573 → **1.675 MiB** | **1,4×** |
| X-Trans 40 MP → JPEG q90 2048 px | RTX 5070 Ti (DX12)† | — | 22,12 s | 15,18 s / **10,64 s** | 2.867 → **3.072 MiB** | **2,1×** *(N04 lùi CPU)* |
| X-Trans 40 MP → JPEG q90 2048 px | RTX 5070 Ti (Vulkan) | — | — | 3,41 s / **2,50 s** | **1.535 MiB** | *(8,8× vs DX12 P1)* |
| X-Trans 40 MP → JPEG q90 2048 px | AMD Radeon iGPU (DX12)† | — | 20,02 s | 26,85 s / **22,40 s** | 2.981 → **3.232 MiB** | **0,89×** *(N04 lùi CPU + N04N iGPU)* |
| X-Trans 40 MP → TIFF 16-bit full | RTX 5070 Ti (DX12)† | — | 20,03 s | 15,17 s / **10,84 s** | 2.862 → **3.062 MiB** | **1,8×** *(N04 lùi CPU)* |
| X-Trans 40 MP → TIFF 16-bit full | RTX 5070 Ti (Vulkan) | — | — | 3,58 s / **2,46 s** | **1.527 MiB** | *(8,1× vs DX12 P1)* |
| Bayer 61 MP → TIFF 16-bit full | RTX 5070 Ti (DX12) | 197,92 s | 22,41 s *(18,34 s ở `db20df17`)* | 7,58 s / **2,95 s** | 3.946 → **2.268 MiB** | **7,6×** *(67,1× vs gốc)* |
| Bayer 61 MP → TIFF 16-bit full | RTX 5070 Ti (Vulkan) | — | — | 4,72 s / **2,86 s** | **2.267 MiB** | — |
| Bayer 61 MP → TIFF 16-bit full | AMD Radeon iGPU (DX12) | — | 21,22 s | 18,93 s / **14,12 s** | 4.149 → **2.412 MiB** | **1,5×** |
| Bayer 61 MP → TIFF 16-bit full | WARP (Warp, N04..N13 CPU) | — | 37,81 s | 43,91 s / **28,79 s** | 3.966 → **3.951 MiB** | **1,3×** |
| X-Trans 61 MP → TIFF 16-bit full | RTX 5070 Ti (DX12)† | — | 31,10 s | 20,13 s / **15,30 s** | 4.033 → **3.723 MiB** | **2,0×** *(N04 lùi CPU)* |
| X-Trans 61 MP → TIFF 16-bit full | RTX 5070 Ti (Vulkan) | — | — | 6,06 s / **3,79 s** | **2.295 MiB** | *(8,2× vs DX12 P1)* |

*(† Trên DX12, cả RTX 5070 Ti và AMD iGPU đều gặp lỗi xác thực pipeline sẵn có `ComputePipeline with 'mk_green_refine' label is invalid` ở `markesteijn.wgsl`, nên N04 X-Trans tự lùi sang CPU còn N04N và N05..N13 vẫn chạy GPU. Trên Vulkan, `mk_green_refine` hợp lệ và N04 X-Trans chạy hoàn toàn trên GPU.)*

**Phân rã theo chặng (Sau P2, lượt warm — lượt cold cộng ~4,5 s DX12 / ~1,4 s Vulkan biên dịch shader và 0,16–0,42 s `noise.estimate`):**

| Kịch bản (Adapter) | Decode | N04 Demosaic | N04N Denoise | `export.gpu_grids` | N05..N13 (`source` phần còn lại) | N17/N18 + GPU wait | Encode (write+finalize) | Tổng warm |
|---|---|---|---|---|---|---|---|---|
| Bayer 24 MP JPEG (RTX 5070 Ti DX12) | 0,062 s | 0,528 s *(GPU)* | 0,362 s *(GPU)* | 0,167 s | 0,117 s *(GPU, 48 tile)* | 0,036 s | 0,079 s | **1,39 s** |
| Bayer 24 MP JPEG (RTX 5070 Ti Vulkan) | 0,066 s | 0,318 s *(GPU)* | 0,337 s *(GPU)* | 0,187 s | 0,107 s *(GPU, 48 tile)* | 0,175 s | 0,078 s | **1,30 s** |
| Bayer 24 MP JPEG (AMD iGPU DX12) | 0,063 s | 0,977 s *(GPU)* | 2,458 s *(GPU)* | 0,379 s | 0,193 s *(GPU, 48 tile)* | 0,798 s | 0,094 s | **5,00 s** |
| Bayer 24 MP JPEG (WARP) | 0,064 s | 1,377 s *(CPU)* | 1,093 s *(CPU)* | — | 2,864 s *(CPU, 48 tile)* | 2,423 s | 0,065 s | **7,92 s** |
| X-Trans 40 MP JPEG (RTX 5070 Ti Vulkan) | 0,126 s | 1,041 s *(GPU)* | 0,628 s *(GPU)* | 0,329 s | 0,185 s *(GPU, 48 tile)* | 0,050 s | 0,104 s | **2,50 s** |
| X-Trans 40 MP JPEG (RTX 5070 Ti DX12)† | 0,103 s | 8,473 s *(CPU)* + 0,722 s *(fail)* | 0,703 s *(GPU)* | 0,295 s | 0,166 s *(GPU, 48 tile)* | 0,039 s | 0,077 s | **10,64 s** |
| Bayer 61 MP TIFF16 (RTX 5070 Ti DX12) | 0,161 s | 0,733 s *(GPU)* | 0,969 s *(GPU)* | 0,490 s | 0,285 s *(GPU, 70 tile)* | 0,148 s | 0,199 s | **2,95 s** |
| Bayer 61 MP TIFF16 (RTX 5070 Ti Vulkan) | 0,157 s | 0,754 s *(GPU)* | 0,909 s *(GPU)* | 0,504 s | 0,232 s *(GPU, 70 tile)* | 0,149 s | 0,196 s | **2,86 s** |
| Bayer 61 MP TIFF16 (AMD iGPU DX12) | 0,157 s | 1,849 s *(GPU)* | 7,245 s *(GPU)* | 1,466 s | 0,471 s *(GPU, 247 tile)* | 2,771 s | 0,196 s | **14,12 s** |
| Bayer 61 MP TIFF16 (WARP) | 0,160 s | 3,556 s *(CPU)* | 2,770 s *(CPU)* | — | 7,957 s *(CPU, 247 tile)* | 14,201 s | 0,203 s | **28,79 s** |
| X-Trans 61 MP TIFF16 (RTX 5070 Ti Vulkan) | 0,216 s | 1,407 s *(GPU)* | 1,002 s *(GPU)* | 0,552 s | 0,258 s *(GPU, 70 tile)* | 0,178 s | 0,211 s | **3,79 s** |
| X-Trans 61 MP TIFF16 (RTX 5070 Ti DX12)† | 0,153 s | 13,236 s *(CPU)* + 0,184 s *(fail)* | 0,655 s *(GPU)* | 0,529 s | 0,265 s *(GPU, 70 tile)* | 0,130 s | 0,215 s | **15,30 s** |

*(Ghi chú: `node N04N` và `export.gpu_grids` chạy lười bên trong lần gọi `export.source` đầu tiên, nên cột N05..N13 ghi phần thời gian còn lại `export.source − N04N − export.gpu_grids`, và cột N17/N18 + GPU wait ghi `export.render − export.source`.)*

**Các mục tiêu vẫn chưa đạt và nguyên nhân rõ ràng:**
1. **SPEC-P11 AC-P11-16 (`Export render` dGPU ≤ 0,9 s cho 24 MP và ≤ 2,3 s cho 61 MP):** trên RTX 5070 Ti, chỉ tính phần render (`N04 + export.render`) hiện đạt **1,21 s** DX12 / **1,12 s** Vulkan (24 MP, vượt 0,22–0,31 s) và **2,63 s** DX12 / **2,55 s** Vulkan (61 MP, vượt 0,25–0,33 s); tổng toàn luồng warm là **1,39 / 1,30 s** và **2,95 / 2,86 s**. Chi phí còn lại nằm chủ yếu ở 3 lượt đọc-ghi RAM↔GPU lặp lại trên toàn ảnh L0 (N04 readback về RAM cho `opposed` highlight → N04N tải lên/đọc lại theo dải → `export.gpu_grids` tải lại lên GPU → từng tile N05..N13 tải lại lên GPU). Để đạt ≤ 0,9 / 2,3 s cần giữ dữ liệu trung gian trên GPU hoặc gộp bước `opposed` highlight và N04N ngay trên GPU.
2. **X-Trans trên DX12 (10,64 s 40 MP / 15,30 s 61 MP; RAM 3,07–3,72 GiB):** `markesteijn.wgsl` tạo pipeline `mk_green_refine` không hợp lệ trên DX12 (đã đạt trên Vulkan: 2,50 s / 3,79 s, RAM 1,53 / 2,30 GiB), buộc N04 X-Trans lùi về CPU. Cần task sửa tương thích HLSL/FXC cho `mk_green_refine`.
3. **iGPU (AMD Radeon Tier C: 5,00 s 24 MP / 14,12 s 61 MP) và WARP 61 MP (28,79 s > 24 s CPU):** trên AMD iGPU tích hợp, N04N GPU (2,46 s 24 MP / 7,25 s 61 MP) chậm hơn CPU đa luồng (1,11 s / 3,95 s), kéo X-Trans 40 MP chậm hơn bản P1 (22,40 s vs 20,02 s); nên giữ N04N trên CPU cho adapter tích hợp Tier C. WARP 61 MP vượt mốc 24 s vì N17/N18 vẫn chạy trên WARP (13,98 s `gpu_wait`).
4. **Tier B, Iris Xe và RAW nén từ máy ảnh thật:** chưa đo (M-A là Tier A + AMD iGPU Tier C, DNG tổng hợp không nén).

### 2.2 Sửa `markesteijn.wgsl` cho DX12 FXC và đo lại xuất X-Trans 40/61 MP (T-P12-15, 2027-01-02)

Trên Windows không có `dxcompiler.dll` trong `PATH` (máy người dùng thông thường), `wgpu` dùng trình biên dịch **FXC** (`d3dcompiler_47.dll`) cho DX12. Trước sửa, chỉ mục động trên thành phần `vec2<f32>` (`sum[cq / 2u] += ...`, `wsum[cq / 2u] += ...` trong `chroma()` và `rb[c / 2u] = mos(p)` trong `mk_rb_dirs`) khiến FXC báo `error X3500: array reference cannot be used as an l-value; not natively addressable` và `error X3511: forced to unroll loop, but unrolling failed` ở `mk_green_refine` và `mk_rb_dirs`, làm `ComputePipeline with 'mk_green_refine' label is invalid` và buộc N04 X-Trans lùi sang CPU trên cả NVIDIA và AMD.

Sau khi thay bằng nhánh `.x`/`.y` tương đương từng bit trong `crates/literaw-gpu/shaders/demosaic/markesteijn.wgsl`:
- `demosaic_mk3` đạt 7/7 trên Windows RTX 5070 Ti với DX12 FXC, DX12 DXC và Vulkan (cùng parity: `m3_hypotheses_match_cpu` max abs ≤ 2,68e-7 ≤ 1e-4; `m3_gpu_matches_cpu` mean ≤ 0,0256, p95 ≤ 0,0640, p99 ≤ 0,5440) và trên Linux llvmpipe; `demosaic_mk1` đạt 4/4 trên DX12 FXC.
- Đo lại luồng xuất GPU (`open_image_ipc --release --ignored --exact speed::report`, DNG X-Trans tổng hợp không nén, harness nhánh GPU export `d61b67c0` + sửa `markesteijn.wgsl`; DX12 chạy với `PATH` chỉ gồm `Windows\System32` để ép dùng FXC thật):

| Kịch bản (DNG tổng hợp) | Adapter (Backend) | Trước sửa DX12 FXC (warm, CPU N04) | Sau sửa (cold / warm) | N04.gpu (warm) | N04N (warm) | RAM đỉnh |
|---|---|---|---|---|---|---|
| X-Trans 40 MP (`7728×5152`) → JPEG q90 2048 px | RTX 5070 Ti (DX12 FXC) | 10,64 s (PR #762) / 13,05 s (`d61b67c0`) | 9,93 s / **3,16 s** | 1,476 s | 0,808 s | **1.576 MiB** |
| X-Trans 40 MP (`7728×5152`) → JPEG q90 2048 px | RTX 5070 Ti (Vulkan) | — | 5,92 s / **2,69 s** | 1,056 s | 0,768 s | **1.588 MiB** |
| X-Trans 61 MP (`9504×6336`) → TIFF 16-bit full | RTX 5070 Ti (DX12 FXC) | 15,30 s (PR #762) | 11,00 s / **4,82 s** | 2,163 s | 1,195 s | **2.271 MiB** |
| X-Trans 61 MP (`9504×6336`) → TIFF 16-bit full | RTX 5070 Ti (Vulkan) | — | 6,54 s / **4,45 s** | 1,678 s | 1,296 s | **2.290 MiB** |

*(Trên AMD Radeon(TM) Graphics iGPU `1002:13c0:0` với DX12 FXC, `mk_green_refine` cũng biên dịch và chạy hoàn toàn trên GPU không lỗi xác thực; tuy nhiên trên iGPU 2 CU này M3 GPU tốn 53,35 s ở 40 MP cold nên chậm hơn CPU đa luồng — tương tự ghi nhận cho N04N ở iGPU Tier C.)*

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
