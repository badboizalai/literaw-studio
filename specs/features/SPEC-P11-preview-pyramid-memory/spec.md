---
id: SPEC-P11
title: Preview pyramid, viewport/zoom 1:1 theo tile, tile export, ngân sách bộ nhớ RAM/VRAM
status: Approved
version: 0.3
owner: Tech Lead (A, R) · GPU Engineer (R) · Image Scientist (C) · QA (C) · Frontend Engineer (C, canvas/zoom)
refs:
  fr: [FR-006, FR-029, FR-178, FR-147, FR-176]
  us: [US-001, US-022, US-106, US-100, US-082]
  nfr: [NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-015, NFR-016, NFR-017, NFR-018, NFR-019, NFR-024, NFR-033, NFR-034, NFR-039]
  adr: [ADR-005, ADR-001, ADR-004]
---
# SPEC-P11 — Preview pyramid, tile export và ngân sách bộ nhớ

> Thuật ngữ: Concept Clarity §2 (**Preview** vs **Export**, Scene-referred), §3 (preview vs export ΔE00 p95 ≤ 1.0); `02_IMAGE_PIPELINE` §4 (pyramid L0–L4), §6 (tile export), §7 (ngân sách bộ nhớ); SPEC-P02 (`RenderRequest`, `RenderScheduler`, `NodeCache`, `Quality`); SPEC-F02 (`PreviewSink`, `FrameHandle`). Số đo thực: SPEC-F01 verification (LibRaw unpack trên Windows).

## 1. Bối cảnh & mục tiêu
P02 là khung đồ thị (node, cache key, scheduler latest-wins); F02 chứng minh đường đưa khung hình lên WebView2. P11 là lớp **"đặt pixel ở đâu và tốn bao nhiêu bộ nhớ"**: dựng pyramid L0–L4 từ ảnh demosaic, chọn level theo zoom/chất lượng, render vùng nhìn thấy theo tile 512² khi zoom ≥ 100 %, xuất ảnh full-res theo tile 1024² với halo + pass toàn cục, và **giữ RAM/VRAM trong ngân sách** trên máy 8 GB RAM / iGPU (NFR-016…018, NFR-024) bằng thang suy giảm có kiểm soát.
Mục tiêu đo được: JPEG nhúng < 300 ms (NFR-003); khung pipeline đầu tiên 24MP < 1,5 s, 61MP < 2,5 s p95 Tier B (NFR-001/002); zoom 1:1 tile đầu ≤ 200 ms, pan ≥ 55 FPS (NFR-005); tile export không có đường nối (TC-INT-PIPE-009) và preview ≈ export SSIM ≥ 0,98 (NFR-039, BR-034); VRAM ≤ 1,5 GB ở 24MP, ≤ 3 GB ở 61MP (NFR-018); không rò bộ nhớ (NFR-019).

## 2. Phạm vi
- Trong phạm vi:
  - `PreviewPyramid` mỗi session: L0 (full, lazy, theo tile) … L4 (1/16); dựng ngay sau N04 (demosaic + giai đoạn H; CHG-003) bằng box-filter 2× trong linear; N04N denoise và N04R heal chạy trên level L được yêu cầu (DEC-152, CHG-005/006) nên đổi denoise/heal không dựng lại pyramid; mỗi level có cache key riêng (`level` trong key P02).
  - Chuỗi mở ảnh: ảnh nhúng → half-size (binning trực tiếp từ mosaic) → L2/L3 → nền L1/L0; nhận patch params khi đang nạp.
  - `LevelSelector`: công thức chọn level theo zoom, DPR, chất lượng (`interactive`/`settled`) và cài đặt **Chất lượng preview** Low/Med/High (FR-178).
  - `ViewportRenderer`: zoom ≥ 100 % → tile 512² từ L0 + halo, LRU 64 tile, ưu tiên tâm viewport, pan bằng blit tile đã cache.
  - `MemoryBudget` + `MemoryLedger`: ngân sách RAM/VRAM theo máy, hạch toán theo hạng mục, **thang suy giảm** và event `dev://degraded`.
  - `SessionResidency`: số session thường trú (1–3, `performance.max_sessions`), giải phóng GPU của session không hoạt động.
  - `TilePlanner` + `GlobalPasses` + `TileExporter`: tile 1024² (512² khi thiếu VRAM), halo theo node, pass toàn cục 1/8 res, pipeline 3 giai đoạn, đẩy dải hàng vào `RowSink` (P12 mã hóa).
  - `render_thumbnail` ưu tiên thấp cho U02 (thumbnail "đã chỉnh", ảnh không có JPEG nhúng).
  - Khôi phục device lost cho preview và export; quay CPU khi không có GPU.
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán từng node (P03–P10, M/R/L); cache key, scheduler latest-wins, `CancellationToken` (P02).
  - Cơ chế đưa khung lên WebView2 (F02), canvas/zoom UI, trước/sau, histogram (U04/U03).
  - Mã hóa tệp, resize/sharpen đầu ra N19, metadata (P12); hàng đợi/batch (U08).
  - Chọn GPU/backend (FR-176 — chỉ tiêu thụ kết quả: tier, VRAM, UMA), màn hình Cài đặt (U09).
  - Ngân sách VRAM model AI (M02, DEC-035) — P11 chỉ trừ phần M02 báo cáo khỏi ngân sách chung.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P11-01 | Ubiquitous | Mỗi session SHALL có `PreviewPyramid` gồm L0 (100 %), L1 (1/2), L2 (1/4), L3 (1/8), L4 (1/16), lưu RGBA16F linear Rec.2020 (DEC-019); L(k+1) SHALL dựng từ L(k) bằng trung bình 2×2 trong linear (không gamma); L0 SHALL chỉ tồn tại theo tile khi zoom ≥ 100 % hoặc export. | 02_PIPELINE §4, FR-029 |
| REQ-P11-02 | Event | WHEN `dev_open_image{imageId}` được gọi, hệ thống SHALL trả `previewInit.embeddedJpegUrl` (ảnh nhúng P01, xoay đúng) và ảnh nhúng SHALL hiển thị ≤ 300 ms p95 (Tier B, SSD) trước khi decode RAW xong. | FR-006, NFR-003, US-001 |
| REQ-P11-03 | Event | WHEN decode mosaic xong, hệ thống SHALL dựng half-size (binning 2×2 trực tiếp từ CFA Bayer; X-Trans dùng demosaic nhanh 1/3) → L2 và phát khung `final=false` rồi `final=true` ở L2; thời gian từ lệnh mở tới khung pipeline đầu tiên SHALL < 1,5 s p95 cho RAW 24MP và < 2,5 s p95 cho 61MP (Tier B, SSD, không tính lần khởi tạo GPU đầu tiên của tiến trình); riêng RAF X-Trans nén ≥ 40MP SHALL ≤ 3,0 s p95 (ngưỡng riêng, Q-P11-01). | NFR-001, NFR-002, FR-006 |
| REQ-P11-04 | State | WHILE decode/half-size chưa xong, hệ thống SHALL hiển thị ảnh nhúng kèm trạng thái `dev://render-state{state:'loading'}`, SHALL nhận `dev_set_params` (cập nhật `paramsVersion`, áp khi pyramid sẵn sàng) và SHALL không chặn luồng UI hay IPC khác. | FR-006, BR-035 |
| REQ-P11-05 | Event | WHEN khung pipeline đầu tiên thay ảnh nhúng, UI SHALL chuyển bằng crossfade 120–200 ms (không nháy đen, không đổi kích thước hiển thị > 1 px CSS); khác biệt màu giữa ảnh nhúng và render (do look của máy ảnh) SHALL được đo và báo cáo, không là tiêu chí chặn (Q-P11-02). | FR-006 |
| REQ-P11-06 | Ubiquitous | `LevelSelector` SHALL chọn `level = clamp(floor(log2(s)) + q, 0, 4)` với `s` = số pixel ảnh (sau crop) trên một pixel thiết bị của canvas (CSS px × DPR), `q` = +1 khi `Quality::Interactive`, và hiệu chỉnh theo Chất lượng preview: Low +1, Med 0, High −1 (kẹp 0–4); khi `level` > 0 nhưng kích thước level < kích thước canvas, SHALL chọn level nhỏ hơn kế tiếp (không phóng to mờ ở `settled`). | 02_PIPELINE §4, FR-178, TC-UNIT-PIPE-005 |
| REQ-P11-07 | Event | WHEN `dev_set_viewport` đặt zoom ≥ 100 % (theo pixel thiết bị), `ViewportRenderer` SHALL chia vùng nhìn thấy thành tile 512² trên lưới cố định của L0, render tile thiếu (kèm halo REQ-P11-15) theo thứ tự từ tâm ra, cache LRU tối đa 64 tile (≈ 134 MB VRAM), và tile đầu tiên SHALL hiển thị ≤ 200 ms p95 trên ảnh 61MP Tier B khi L0 mosaic đã nạp. | FR-029, NFR-005, US-022 |
| REQ-P11-08 | State | WHILE người dùng pan ở zoom ≥ 100 %, hệ thống SHALL hiển thị ≥ 55 FPS bằng cách ghép tile đã cache và tile L1 phóng tạm cho vùng chưa có; tile chất lượng thấp SHALL được thay khi tile L0 xong (`final=true` khi đủ). | NFR-005, FR-029 |
| REQ-P11-09 | Event | WHEN params đổi khi đang zoom ≥ 100 %, hệ thống SHALL render lại trước các tile đang thấy (từ node bẩn đầu tiên của P02), đánh dấu tile cache ngoài màn hình là cũ và chỉ render lại khi chúng vào lại viewport. | REQ-P02-11, NFR-004 |
| REQ-P11-10 | Ubiquitous | `MemoryBudget` SHALL được tính khi khởi động và khi đổi GPU/cài đặt: VRAM preview = `min(0,45·VRAM, 1,5 GB)` (GPU rời) hoặc `min(0,25·RAM khả dụng, 1 GB)` (UMA/iGPU), trừ phần M02 đang giữ; RAM làm việc mục tiêu ≤ 800 MB cho 1 ảnh 24MP, ≤ 1,8 GB cho 102MP; `MemoryLedger` SHALL hạch toán byte theo hạng mục (mosaic, pyramid, tile L0, node cache, mask, export, ảnh nhúng prefetch) và cung cấp số liệu cho thanh trạng thái U01. | 02_PIPELINE §7, NFR-016, NFR-017, NFR-018, REQ-P02-13 |
| REQ-P11-11 | Unwanted | IF một cấp phát làm tổng vượt ngân sách hoặc wgpu báo hết bộ nhớ THEN hệ thống SHALL áp thang suy giảm theo thứ tự: (1) evict tile L0 và L1 không thấy, (2) session không hoạt động về chỉ giữ L3 + params, (3) preview `settled` hạ thêm 1 level và tile 100 % 512²→256², (4) chuyển executor CPU cho generation đó; khi vào bậc 2 hoặc 3, hệ thống SHALL phát `dev://degraded{reason:'low_memory'}` một lần cho tới khi phục hồi, khi vào bậc 4 SHALL phát `dev://degraded{reason:'cpu_fallback'}` một lần (giá trị có sẵn trong `DegradeReason` F04), và SHALL không crash hay mất params. | 02_PIPELINE §7, REQ-P02-17, NFR-018, TC-INT-PIPE-015 |
| REQ-P11-12 | Event | WHEN mở ảnh mới mà số session thường trú đạt `performance.max_sessions` (1–3, mặc định 3; giá trị hiệu lực = 1 khi RAM tổng < 12 GiB bất kể cài đặt — Q-P11-06), hệ thống SHALL giải phóng session ít dùng nhất (sau autosave P13): giải phóng toàn bộ texture/mosaic, giữ params và L4 để quay lại nhanh. | 01_ARCH, NFR-016, NFR-024 |
| REQ-P11-13 | Ubiquitous | Cài đặt Chất lượng preview (Low/Med/High, mặc định `auto` = Med cho Tier A/B, Low cho Tier C) và giới hạn số luồng CPU (`performance.threads`, mặc định = số lõi vật lý − 1) SHALL áp dụng không cần khởi động lại; ở Low trên iGPU Tier C, kéo slider SHALL giữ ≥ 30 FPS (p95 ≤ 33 ms/khung, preview fit-screen 24MP). | FR-178, US-106, NFR-004 |
| REQ-P11-14 | Ubiquitous | `TilePlanner` SHALL lập tile trong **không gian ảnh đầu ra** (sau crop và resize của P12, resize gộp vào lần resample duy nhất của N17) và chia thành tile 1024² (512² khi VRAM preview < 1 GB, Tier C, hoặc bậc suy giảm ≥ 3), mỗi tile có halo `H = roundup16(max halo của node đang bật ở scale export)` (halo NR N04N = 30 px nằm sau N04, trong ngưỡng halo 32 của P02 — CHG-005; halo N04R = bán kính vùng nguồn tối đa của op, giới hạn theo M06, tile planner dùng `source_bbox` của op — CHG-006; halo giai đoạn H của N04 theo P05 — CHG-003); các tile (không tính halo) SHALL phủ đúng ảnh, không chồng, thứ tự hàng-trước theo dải. | 02_PIPELINE §6.1, §3.2, TC-UNIT-PIPE-004 |
| REQ-P11-15 | Ubiquitous | Node khai báo `global` (N08 low-freq base, dehaze airlight, thống kê auto, clarity base) SHALL được tính **một lần** trên ảnh 1/8 res (`GlobalPasses`) và lấy mẫu bilinear theo tọa độ chuẩn hóa ở cả export lẫn preview mọi level, để preview và export dùng cùng dữ liệu toàn cục. | 02_PIPELINE §6.3, NFR-039 |
| REQ-P11-16 | Event | WHEN `TileExporter` chạy một ảnh, hệ thống SHALL pipeline 3 giai đoạn (upload tile n+1 ‖ compute tile n ‖ readback tile n−1, double buffer), chạy N18 (P04) và N19 (output sharpening do P12 cung cấp) trên tile, ghép tile đã lượng tử 8/16-bit thành dải hàng (cao = cỡ tile) và đẩy dải theo thứ tự trên→dưới vào `RowSink` (P12); VRAM đỉnh của export SHALL ≤ 0,45 GB với mọi kích thước ≤ 102MP và RAM thêm ≤ 400 MB ngoài mosaic. | 02_PIPELINE §6.1, §7, FR-147 |
| REQ-P11-17 | Ubiquitous | Ảnh export theo tile SHALL khớp render toàn khung (ảnh ≤ 24MP render 1 tile duy nhất) ΔE00 max ≤ 0,1 khi không có node `global`, và ΔE00 p99 ≤ 0,3 khi có (do lấy mẫu 1/8); không có đường nối nhìn thấy ở biên tile; kết quả với tile 512² và 1024² SHALL khớp nhau ±1 LSB (16-bit). | 02_PIPELINE §6.1, TC-INT-PIPE-009, NFR-034 |
| REQ-P11-18 | Ubiquitous | Preview `settled` ở L2 và export cùng params thu về cùng kích thước (box filter linear) SHALL đạt ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98 trên bộ golden; pyramid L2 SHALL khớp L0 thu nhỏ ΔE00 mean ≤ 1,0. | NFR-039, BR-034, Concept §3, TC-INT-PIPE-010 |
| REQ-P11-19 | Ubiquitous | Thời gian render export (không tính decode và mã hóa) SHALL ≤ 0,9 s (24MP) và ≤ 2,3 s (61MP) trên GPU rời tham chiếu, ≤ 2,5 s / ≤ 6,5 s trên Iris Xe, ≤ 9 s / ≤ 24 s trên đường CPU, chưa tính node AI. | 02_PIPELINE §6.2, NFR-006, NFR-007 |
| REQ-P11-20 | Event | WHEN token hủy của job export được kích hoạt, `TileExporter` SHALL dừng ở biên tile kế tiếp ≤ 200 ms, giải phóng buffer tile/dải, báo `RowSink::abort` và trả `E_CANCELLED`. | REQ-P02-15, FR-139, BR-035 |
| REQ-P11-21 | Unwanted | IF wgpu báo device lost trong preview hoặc export, hoặc người dùng đổi `gpu.switch` (REQ-U09-10), THEN hệ thống SHALL tạo lại device (`GpuContext` tái khởi tạo; P11 cung cấp, tái dùng đường device-lost; CHG-009), nạp lại mosaic từ RAM, dựng lại L2 và render generation hiện tại trong < 3 s, phát `dev://degraded{reason:'gpu_lost'}` (device lost) hoặc `dev://degraded{reason:'gpu_switch'}` (đổi GPU, CHG-009); export đang chạy SHALL làm lại ảnh hiện tại từ tile đầu (RowSink nhận `restart`), không mất params hay file đích dở dang. | NFR-033, TC-INT-PIPE-014 |
| REQ-P11-22 | Ubiquitous | Cùng ảnh, params, adapter và phiên bản, ảnh export SHALL bit-identical giữa các lần chạy và giữa tile 512²/1024² ở 8-bit; giữa các GPU khác nhau SHALL ±1 LSB (8-bit) cho pipeline không AI. | NFR-034, REQ-P02-18, DEC-033 |
| REQ-P11-23 | Event | WHEN một generation render xong (mọi level/tile), hệ thống SHALL gửi khung tới `PreviewSink` (F02) kèm `gen`, `params_version`, `level`, `is_final`, vùng `dirty`, và phát `dev://preview-frame` (DEC-028); khung có `gen` cũ hơn khung đã gửi SHALL bị bỏ. | DEC-028, SPEC-F02 |
| REQ-P11-24 | Event | WHEN U02 yêu cầu `render_thumbnail{imageId, edge, params}`, hệ thống SHALL render bằng đường half-size ở level gần `edge` nhất (L3/L4) với ưu tiên thấp nhất, nhường GPU khi có session đang tương tác (tạm dừng ở biên pass), và trả RGBA8 sRGB. | FR-006, REQ-P02-16 |
| REQ-P11-25 | Ubiquitous | Mở/đóng 500 ảnh liên tiếp (24MP và 61MP xen kẽ) SHALL không tăng working set > 5 % và VRAM đã cấp phát SHALL về mức nền ±32 MB sau khi đóng hết session. | NFR-019 |
| REQ-P11-26 | State | WHILE không có session nào mở trong ≥ 60 s, hệ thống SHALL giải phóng cache tile/node/pyramid và staging buffer để RAM idle < 400 MB working set. | NFR-015 |
| REQ-P11-27 | Optional | WHERE RAM ≥ 16 GB và ngân sách còn ≥ 30 %, hệ thống SHALL prefetch ảnh kế tiếp trong filmstrip Develop (decode + L2 với params từ sidecar, ưu tiên thấp) để chuyển ảnh hiển thị khung pipeline ≤ 300 ms p95. | NFR-001, US-001 |
| REQ-P11-28 | Ubiquitous | Mọi control zoom/chất lượng preview do spec này định nghĩa SHALL có `ToolKey` 4 trường (DEC-007, DEC-010); log/span/số liệu bộ nhớ SHALL không chứa đường dẫn (DEC-025), chỉ `sessionId`/`imageId`. | DEC-007, DEC-010, DEC-025 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P11-01** (REQ-P11-01) — Given ảnh 24MP đã decode, When dựng pyramid, Then L1–L4 có kích thước `ceil(w/2^k) × ceil(h/2^k)`, mỗi pixel L(k+1) = trung bình 4 pixel L(k) trong linear (sai số ≤ 1e-3 so với tham chiếu CPU f64), L0 không được cấp phát toàn khung khi zoom < 100 %.
  - Kiểm chứng: TC-UNIT-PYR-001
- **AC-P11-02** (REQ-P11-02, -03) — Given bộ mở ảnh Tier B SSD gồm 20 RAW 24MP (ARW, CR3, NEF, RW2, ORF, DNG, RAF 26MP nén lossless) và 20 RAW 61MP, cache lạnh, When mở lần lượt, Then ảnh nhúng ≤ 300 ms p95, khung pipeline đầu tiên ≤ 1,5 s p95 (24MP) và ≤ 2,5 s p95 (61MP); kết quả từng định dạng được ghi riêng; RAF X-Trans nén ≥ 40MP (X-T5) đo riêng với ngưỡng ≤ 3,0 s p95 (Q-P11-01).
  - Kiểm chứng: TC-PERF-PYR-001, TC-PERF-PYR-002
- **AC-P11-03** (REQ-P11-04) — Given RAW đang decode (decoder mock chậm 2 s), When gửi 10 `dev_set_params` và gọi `lib_list_images` song song, Then mọi lệnh trả ≤ 50 ms, `paramsVersion` = 10, khung pipeline đầu tiên phản ánh params version 10, `dev://render-state` đi `loading → rendering → idle`.
  - Kiểm chứng: TC-INT-PYR-001
- **AC-P11-04** (REQ-P11-05) — Given 30 ảnh của 6 hãng, When khung pipeline thay ảnh nhúng, Then không có khung đen/trống (trace canvas), kích thước hiển thị lệch ≤ 1 px CSS, crossfade 120–200 ms; ΔE00 trung bình ảnh nhúng↔render được ghi vào báo cáo.
  - Kiểm chứng: TC-E2E-PYR-001
- **AC-P11-05** (REQ-P11-06) — Given bảng (ảnh 6000×4000, canvas 1500×1000 CSS, DPR 1/1,5/2, zoom fit/50 %/100 %/200 %, Interactive/Settled, Low/Med/High), When `LevelSelector` chạy, Then level khớp bảng kỳ vọng 100 %; không bao giờ < 0 hay > 4; `settled` không chọn level nhỏ hơn canvas.
  - Kiểm chứng: TC-UNIT-PIPE-005, TC-UNIT-PYR-002
- **AC-P11-06** (REQ-P11-07, -08) — Given ảnh 61MP đã mở, Tier B, When zoom 100 % vào mắt rồi pan liên tục 5 s, Then tile đầu tiên ≤ 200 ms p95 (30 lần), pan ≥ 55 FPS p5, không quá 64 tile trong cache, vùng chưa có tile hiển thị L1 phóng tạm rồi được thay.
  - Kiểm chứng: TC-PERF-PYR-003, TC-INT-PYR-002
- **AC-P11-07** (REQ-P11-09) — Given đang zoom 100 % với 40 tile trong cache (12 tile thấy), When đổi `tone.shadows`, Then chỉ 12 tile thấy được render trước (đếm dispatch qua span), 28 tile còn lại bị đánh dấu cũ, không render cho tới khi vào viewport.
  - Kiểm chứng: TC-INT-PYR-003
- **AC-P11-08** (REQ-P11-10) — Given máy giả lập (VRAM 4 GB rời; UMA RAM 8 GB; UMA 16 GB; M02 giữ 300 MB), When tính `MemoryBudget`, Then ngân sách VRAM = 1,5 GB / 1 GB → min(0,25·RAM khả dụng, 1 GB) / … trừ 300 MB đúng công thức; tổng hạng mục của `MemoryLedger` khớp cấp phát thực (wgpu allocator report) ±5 %.
  - Kiểm chứng: TC-UNIT-PYR-003, TC-INT-PYR-004
- **AC-P11-09** (REQ-P11-11) — Given giới hạn VRAM giả lập 256 MB và ảnh 61MP, When zoom 100 % rồi kéo slider 30 s rồi export, Then các bậc suy giảm xảy ra đúng thứ tự (log span), `dev://degraded{reason:'low_memory'}` phát đúng 1 lần (và `cpu_fallback` đúng 1 lần nếu tới bậc 4), không crash, params không đổi, export hoàn tất.
  - Kiểm chứng: TC-INT-PIPE-015, TC-INT-PYR-005
- **AC-P11-10** (REQ-P11-12) — Given `max_sessions` = 2 và 2 session mở, When mở ảnh thứ 3, Then session cũ nhất được autosave rồi giải phóng (VRAM giảm ≥ 90 % phần của nó), quay lại ảnh đó hiển thị L4 ngay và khung L2 ≤ thời gian mở lạnh; params giữ nguyên.
  - Kiểm chứng: TC-INT-PYR-006
- **AC-P11-11** (REQ-P11-13) — Given Iris Xe (Tier C mô phỏng bằng Tier B iGPU) và Chất lượng preview = Low, When kéo slider Exposure liên tục 10 s trên ảnh 24MP fit-screen, Then p95 thời gian input→present ≤ 33 ms; đổi Low→High không khởi động lại và khung kế tiếp dùng level mới; `performance.threads = 2` làm rayon pool còn 2 luồng.
  - Kiểm chứng: TC-PERF-PYR-004, TC-UNIT-PYR-004
- **AC-P11-12** (REQ-P11-14) — Given ảnh 102MP, 61MP, 24MP và kích thước lẻ (6001×3999), tile 512/1024, halo 0–96, When lập kế hoạch, Then tổng diện tích lõi = diện tích ảnh, không chồng, halo ≥ bán kính cần và là bội 16, thứ tự theo dải (proptest 1.000 cấu hình).
  - Kiểm chứng: TC-UNIT-PIPE-004, TC-UNIT-PYR-005
- **AC-P11-13** (REQ-P11-15, -17) — Given bộ golden 24MP và 61MP với (a) chỉ node cục bộ, (b) có tone LLF + clarity + dehaze, When export theo tile 1024², 512² và render 1 tile toàn khung, Then (a) ΔE00 max ≤ 0,1, (b) ΔE00 p99 ≤ 0,3, không có đường nối (gradient tại biên tile không vượt phân bố trong tile), 512² vs 1024² khớp ±1 LSB 16-bit.
  - Kiểm chứng: TC-INT-PIPE-009, TC-GOLD-PYR-001
- **AC-P11-14** (REQ-P11-16) — Given ảnh 102MP, When export TIFF 16-bit qua `RowSink` giả, Then dải đến đúng thứ tự, mỗi hàng đúng 1 lần, VRAM đỉnh ≤ 0,45 GB, RAM thêm ngoài mosaic ≤ 400 MB; với 3 giai đoạn chồng nhau, GPU utilization trung bình ≥ 70 % (dGPU).
  - Kiểm chứng: TC-INT-PYR-007, TC-PERF-PYR-005
- **AC-P11-15** (REQ-P11-18) — Given bộ golden G-PYR (12 ảnh, 6 hãng, có preset mạnh), When so preview `settled` L2 với export thu cùng kích thước, Then ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98 mỗi ảnh; L2 vs L0 thu nhỏ ΔE00 mean ≤ 1,0.
  - Kiểm chứng: TC-GOLD-PYR-002, TC-INT-PIPE-010
- **AC-P11-16** (REQ-P11-19) — Given 20 ảnh 24MP và 10 ảnh 61MP, params mặc định + preset "Cưới sáng", When đo thời gian render export (span `export.render`), Then median ≤ ngưỡng REQ-P11-19 trên từng máy tham chiếu (dGPU, Iris Xe, CPU).
  - Kiểm chứng: TC-PERF-PYR-005
- **AC-P11-17** (REQ-P11-20) — Given export 61MP đang ở tile 20/60, When hủy, Then dừng ≤ 200 ms, `RowSink::abort` được gọi đúng 1 lần, VRAM về mức trước export ±16 MB, job kết thúc `E_CANCELLED`.
  - Kiểm chứng: TC-INT-PYR-008
- **AC-P11-18** (REQ-P11-21) — Given preview đang hiển thị và một export đang chạy, When mô phỏng device lost, Then preview khôi phục < 3 s, export làm lại ảnh hiện tại và ra kết quả bit-identical với lần chạy không lỗi; không có file đích dở dang.
  - Kiểm chứng: TC-INT-PIPE-014, TC-INT-PYR-009
- **AC-P11-19** (REQ-P11-22) — Given 10 ảnh golden, When export 2 lần trên cùng adapter và 1 lần trên adapter khác (CI dGPU + WARP), Then hash 8-bit bằng nhau cùng adapter; khác adapter chênh ≤ 1 LSB mọi pixel.
  - Kiểm chứng: TC-INT-PIPE-012, TC-GOLD-PYR-003
- **AC-P11-20** (REQ-P11-23) — Given kéo slider nhanh tạo 50 generation, When sink nhận khung, Then không khung nào có `gen` lùi, khung cuối có `params_version` mới nhất và `is_final=true`; event `dev://preview-frame` mang `level` đúng.
  - Kiểm chứng: TC-INT-PYR-010
- **AC-P11-21** (REQ-P11-24) — Given session Develop đang kéo slider và U02 gửi 50 yêu cầu `render_thumbnail`, When đo, Then p95 slider không suy giảm quá 10 % so với không có yêu cầu thumbnail; thumbnail trả RGBA8 sRGB cạnh dài = `edge` ±1 px.
  - Kiểm chứng: TC-INT-PYR-011
- **AC-P11-22** (REQ-P11-25, -26) — Given soak 500 lần mở/đóng (24/61MP xen kẽ), When đo working set và VRAM, Then tăng < 5 % so với lần 10, VRAM về nền ±32 MB; sau 60 s không session, RAM working set < 400 MB.
  - Kiểm chứng: TC-PERF-PYR-006
- **AC-P11-23** (REQ-P11-27) — Given RAM 16 GB và filmstrip Develop 20 ảnh, When nhấn → 19 lần cách nhau 2 s, Then khung pipeline của ảnh kế ≤ 300 ms p95; với RAM 8 GB, prefetch không chạy.
  - Kiểm chứng: TC-PERF-PYR-007
- **AC-P11-24** (REQ-P11-28) — Given build UI, When chạy lint `require-help-key` và quét log/span của TC-PERF-PYR-006, Then mọi control zoom/chất lượng có 4 trường; 0 đường dẫn trong log.
  - Kiểm chứng: TC-UNIT-UI-003, TC-INT-PYR-012

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Ảnh nhúng hiển thị | ≤ 300 ms p95 | E2E trace | TC-PERF-PYR-001 |
| Mở RAW → khung đầu (24MP / 61MP) | < 1,5 s / < 2,5 s p95 Tier B | criterion + trace | TC-PERF-PYR-001, -002 |
| Phân rã 24MP (tham chiếu F01 Windows) | unpack 50–600 ms (A7IV 53, R6 93, Z6II 455, 5D IV 581) + half-size ≤ 60 ms + upload ≤ 40 ms + đồ thị L2 ≤ 150 ms + sink ≤ 30 ms | span | TC-PERF-PYR-001 |
| RAF X-Trans 40MP nén (X-T5) | unpack đo 1,56–2,36 s (median 1,81 s) → khung đầu dự kiến ~2,2–2,7 s; ngưỡng ≤ 3,0 s p95 (Q-P11-01) | span | TC-PERF-PYR-002 |
| Zoom 1:1 tile đầu / pan | ≤ 200 ms / ≥ 55 FPS | trace | TC-PERF-PYR-003 |
| Slider Low iGPU | p95 ≤ 33 ms | trace | TC-PERF-PYR-004 |
| VRAM preview | ≤ min(0,45·VRAM, 1,5 GB); UMA ≤ 1 GB; 61MP ≤ 3 GB (NFR-018) | wgpu report | TC-INT-PYR-004 |
| RAM 24MP / 61MP / 102MP edit | ≤ 800 MB / ≤ 1,5 GB / ≤ 1,8 GB (dưới NFR-016 1,5 GB, NFR-017 2,5 GB) | Performance Counter | TC-PERF-PYR-006 |
| Export render 24MP / 61MP | ≤ 0,9 / 2,3 s dGPU; ≤ 2,5 / 6,5 s Iris Xe | span | TC-PERF-PYR-005 |
| Export VRAM đỉnh | ≤ 0,45 GB (mọi kích thước) | wgpu report | TC-INT-PYR-007 |
| Hủy export | ≤ 200 ms | integration | TC-INT-PYR-008 |
| Device lost | < 3 s | integration | TC-INT-PIPE-014 |
| Tile vs full | ΔE00 max ≤ 0,1 (cục bộ) / p99 ≤ 0,3 (global) | golden | TC-INT-PIPE-009, TC-GOLD-PYR-001 |
| Preview vs export | ΔE00 p95 ≤ 1,0; SSIM ≥ 0,98 | golden | TC-GOLD-PYR-002 |
| Soak | +< 5 % RAM; VRAM ±32 MB | soak | TC-PERF-PYR-006 |

## 6. UX, i18n, tooltip, hướng dẫn
- Tool-leaf có sẵn: `view.zoom.fit`.
- Tool-leaf mới (4 trường, DEC-007/DEC-010): `view.zoom.{fill,actual,double,in,out}` (Fit/Fill/100 %/200 %, phím `Z`/`Ctrl+0`/`Ctrl+1`/`Ctrl++`/`Ctrl+-` do U04 sở hữu (REQ-U04-04) và đăng ký qua ShortcutRegistry U01 — P11 chỉ định nghĩa key `view.zoom.*`, Q-P11-08), `common.settings.performance.{preview_quality,threads,max_sessions}` (control nằm trong màn hình Cài đặt U09; P11 định nghĩa key và ngữ nghĩa).
- Chuỗi thường mới: `view.status.{loading_raw,embedded_preview,refining}`, `common.settings.performance.preview_quality.{auto,low,medium,high}`; banner dùng `common.shell.degraded.{low_memory,gpu_lost,cpu_fallback}` (U01).
- Hướng dẫn (anchor có sẵn, Q-P11-07): `guide_anchor` của `view.zoom.*` = `03-chinh-sua-co-ban#che-do-su-dung`; của `common.settings.performance.*` = `12-cau-hoi-thuong-gap#faq-loi`. Anchor chuyên biệt (zoom — U04 đã đề xuất `03-chinh-sua-co-ban#truoc-sau-va-phong-to`; mục "Máy yếu") do Tech Writer/U06 bổ sung sau, đổi `guide_anchor` khi anchor tồn tại.
- A11y: nhãn "Đang tải ảnh RAW…" là `aria-live="polite"`; mức zoom đọc được bằng trình đọc màn hình (U01 `view.status.zoom`).
- Văn phong: banner tiết kiệm bộ nhớ không đổ lỗi, gợi ý "đóng bớt ảnh đang mở hoặc chọn Chất lượng preview Thấp".

## 7. Dữ liệu & hợp đồng
- `contracts/pyramid_types.rs` — `PreviewPyramid`, `LevelSelector`, `ViewportRenderer`, `TileKey`, `TilePlanner`, `GlobalPasses`, `TileExporter`, `RowSink` (giao diện với P12), `render_thumbnail`.
- `contracts/memory_budget.rs` — `MemoryBudget`, `MemoryLedger`, `Category`, `DegradeStep`, `SessionResidency`.
- `contracts/memory-budget.json` — bảng ngân sách theo hạng máy (tham số dùng cho test và tài liệu), sinh từ Rust khi có (DEC-012).
- IPC: dùng `dev_open_image`, `dev_set_viewport`, `dev_close_image` (05_API §5) — bổ sung `quality` ở `dev_set_viewport` theo P02; mới: `dev_memory_stats` (chẩn đoán, không đường dẫn; byte báo theo MiB kiểu `u32` vì IPC không dùng `u64` — DEC-162). Command đặt trong `crates/literaw-app/src/ipc/commands.rs` (DEC-162). `sessionId` là `String` và `paramsVersion` là `u32` như `SPEC-P02` (`RenderRequest.session_id`, `rev`) và `crates/literaw-app/src/ipc/events.rs`. Event: `dev://preview-frame` (DEC-028), `dev://render-state` thêm giá trị `'loading'` (Q-P11-03 — CHG cộng thêm vào `SPEC-F04` `events.md` trước T-P11-04), `dev://degraded` (`gpu_lost`, `cpu_fallback`, `low_memory`, `gpu_switch` — đã có trong `DegradeReason`).
- Settings (06 §7, schema v2 — DEC-111, CHG-009): P11 sở hữu theo khối `performance.{preview_quality (`auto|low|medium|high`), max_sessions (1–3), threads (1–64; 0 = tự động)}`, đổi nóng qua `settings://changed`; **không còn** `performance.gpu_adapter`/`performance.ai_provider` (chuyển sang khối `gpu`/`ai`, U09/M02).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P02 (`RenderRequest`, scheduler, `NodeCache` budget, `NodeExec`), F02 (`PreviewSink`, đo thực chưa có — verification F02 còn skeleton), P01 (ảnh nhúng, mosaic, `fast_hash`), P03 (half-size/demosaic nhanh X-Trans), P04 (N18 đích preview), P13 (autosave trước khi giải phóng session), M02 (báo VRAM model).
- Rủi ro RISK-008 (không đạt NFR trên máy 8 GB/iGPU) và RISK-003 (X-Trans chậm): ngưỡng Tier C và RAF đo sớm ở T-P11-01; RISK-002 (đưa khung lên WebView2) do F02 xử lý.
- Rủi ro: RAF X-Trans nén ≥ 40MP vượt NFR-001 do LibRaw unpack ~1,8 s trên Windows (F01) — giảm thiểu: hiển thị ảnh nhúng ngay, đánh giá build LibRaw có OpenMP (~1,6 s đo được), ghi ngưỡng riêng (Q-P11-01).
- Rủi ro: wgpu không báo VRAM khả dụng chuẩn xác trên UMA/DX12 — dùng DXGI `IDXGIAdapter3::QueryVideoMemoryInfo` qua crate `windows` (DEC-053, Q-P11-05); fallback ngân sách bảo thủ theo tier khi truy vấn lỗi.
- Rủi ro: pass toàn cục 1/8 làm khác preview L3 khi kéo slider (global tính lại khi params toàn cục đổi) → cache theo `params_hash` section liên quan.
- Phụ thuộc ngược: P12 (`RowSink`), U02 (`render_thumbnail`), U04 (canvas/zoom), U01 (thanh trạng thái bộ nhớ, banner).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P11-01 — NFR-001 (24MP < 1,5 s) và US-001 (RAF 26MP < 1,5 s) không bao trùm RAF X-Trans 40MP nén (X-T5): F01 đo unpack median 1,81 s (1,56–2,36 s) trên Windows, nên khung pipeline đầu khó < 2,5 s; AC-P01-14 (≤ 400 ms decode RAF 26MP) cũng không khớp số đo F01. Đề xuất DEC: ngưỡng riêng **≤ 3,0 s p95 cho X-Trans nén ≥ 40MP**, ảnh nhúng ≤ 300 ms vẫn bắt buộc; đánh giá build LibRaw OpenMP. — Tech Lead + PM — S3 → **Chốt 2026-12-19 (CHG-0020):** Theo đề xuất của spec: ngưỡng riêng **≤ 3,0 s p95** (khung pipeline đầu) cho RAF X-Trans nén ≥ 40MP; ảnh nhúng ≤ 300 ms p95 vẫn bắt buộc; NFR-001/002 giữ nguyên cho mọi định dạng khác. Đã ghi vào REQ-P11-03, AC-P11-02, §5. Không sửa `SPEC-P01` (Approved, AC-P01-14): lệch số đo X-T5 do P01 (T-P01-17) xử lý qua CHG riêng; build LibRaw OpenMP đánh giá trong T-P11-01. Ngoại lệ NFR đồng bộ `02_NFR`/RTM ở đợt sync sau.
- [x] Q-P11-02 — FR-006 "chuyển sang bản decode không giật màu quá ΔE 3": ảnh nhúng mang look của máy ảnh (picture style), render mặc định không mô phỏng look → ΔE có thể > 3 với ảnh bão hòa. Đề xuất DEC: thay bằng tiêu chí "crossfade không nháy" + báo cáo ΔE (REQ-P11-05). — BA + Image Scientist — S3 → **Chốt 2026-12-19 (CHG-0020):** Theo đề xuất: tiêu chí chặn là crossfade 120–200 ms không nháy, lệch kích thước ≤ 1 px CSS; ΔE00 ảnh nhúng↔render chỉ đo và báo cáo (REQ-P11-05, AC-P11-04). Lý do: ảnh nhúng mang picture style của máy, render mặc định không mô phỏng look nên ΔE ≤ 3 không bảo đảm được. Câu chữ FR-006 đồng bộ ở đợt sync sau.
- [x] Q-P11-03 — `dev://render-state` (F04 events.md) chỉ có `idle|rendering|refining`; cần thêm `'loading'` cho giai đoạn decode (REQ-P11-04) — CHG nhỏ cho F04. — Tech Lead — S3 → **Chốt 2026-12-19 (CHG-0020):** Thêm giá trị `'loading'` vào `dev://render-state` bằng **CHG cộng thêm nhỏ vào `SPEC-F04`** (`events.md`, tăng minor `apiVersion` theo REQ-F04-20), lập trước khi hiện thực phần event của T-P11-04; CHG này không sửa F04. Bỏ phương án tạm dùng `'rendering'` sau feature flag.
- [x] Q-P11-04 — Ngưỡng tile vs full: TC-INT-PIPE-009 (08-qa) "ΔE00 max ≤ 0,1", 02_PIPELINE §6.1 và IMP-PIPE-007 "ΔE < 0,3". Spec tách: ≤ 0,1 khi không có node global, p99 ≤ 0,3 khi có. Đề xuất DEC chốt. — QA + Image Scientist — S3 → **Chốt 2026-12-19 (CHG-0020):** Theo **DEC-045**: ΔE00 max ≤ 0,1 khi chỉ có node cục bộ; p99 ≤ 0,3 khi có node toàn cục (pass 1/8 dùng chung preview/export) — đã phản ánh ở REQ-P11-17, AC-P11-13.
- [x] Q-P11-05 — Phát hiện VRAM/UMA: wgpu chưa có API ngân sách bộ nhớ; dùng DXGI `IDXGIAdapter3::QueryVideoMemoryInfo` (Windows) qua `windows` crate — cần xác nhận crate đã có trong BOM (không thấy trong §16) hoặc thêm. — Tech Lead — S3 → **Chốt 2026-12-19 (CHG-0020):** Theo **DEC-053**: crate `windows` (MIT/Apache, đã vào BOM; hiện có trong `Cargo.lock` qua phụ thuộc bắc cầu) dùng cho `IDXGIAdapter3::QueryVideoMemoryInfo`, chỉ `cfg(windows)`; T-P11-06 chạy `cargo deny check` khi thêm phụ thuộc trực tiếp; Linux hoặc truy vấn lỗi → ngân sách bảo thủ theo `wgpu::AdapterInfo` + tier.
- [x] Q-P11-06 — `performance.max_sessions` mặc định 3 (06 §7) trên máy 8 GB RAM với 61MP có thể vượt NFR-017; spec đặt 1 khi RAM < 12 GB — PM/UX xác nhận. — PM — S3 → **Chốt 2026-12-19 (CHG-0020):** Giữ mặc định lưu `performance.max_sessions = 3` (khớp `SPEC-U09` `settings.schema.json`, 06 §7); **giá trị hiệu lực = 1 khi RAM tổng < 12 GiB** bất kể cài đặt (phương án thận trọng giữ NFR-016/017 trên máy 8 GB); U09 hiển thị gợi ý khi bị giới hạn. Đã ghi REQ-P11-12, `memory-budget.json`.
- [x] Q-P11-07 — Hướng dẫn chưa có anchor về zoom/hiệu năng máy yếu; cần Tech Writer bổ sung `03-chinh-sua-co-ban#zoom-va-xem-chi-tiet` (đề xuất). — Tech Writer — S3 → **Chốt 2026-12-19 (CHG-0020):** Dùng anchor đã có: `03-chinh-sua-co-ban#che-do-su-dung` (zoom) và `12-cau-hoi-thuong-gap#faq-loi` (hiệu năng/máy yếu); anchor chuyên biệt do Tech Writer/U06 bổ sung sau, khi đó cập nhật `guide_anchor` (§6). Không chặn duyệt.
- [x] Q-P11-08 — Phím tắt zoom (`Z`, `Ctrl+0/1/+/-`) chưa có trong 01_UX §6; cần UX xác nhận theo BR-033 (Lightroom-like). — UX — S3 → **Chốt 2026-12-19 (CHG-0020):** Phím zoom thuộc **`SPEC-U04`** (REQ-U04-04: `Z`, `Ctrl+0/1/+/-`, đăng ký qua ShortcutRegistry U01); P11 không sở hữu phím, chỉ định nghĩa key `view.zoom.*` (§6). Xác nhận BR-033 khi duyệt U04.
- [x] Q-P11-09 — 02_IMAGE_PIPELINE §3 đặt resize ở N19 (sau N18, tức trong không gian đã mã hóa OETF); spec này gộp resize vào lần resample N17 trong linear (một lần resample, ít aliasing, tile lập theo không gian đầu ra). Cần Image Scientist duyệt và cập nhật 02_PIPELINE — liên kết Q-P12-04. — Image Scientist + Tech Lead — S3 → **Chốt 2026-12-19 (CHG-0020):** Theo **DEC-046**: resize nằm trong resample tuyến tính N17, N19 chỉ còn output sharpening; nhất quán `SPEC-P10` Q-P10-09 (Approved). Đồng bộ `02_IMAGE_PIPELINE` §3 ở đợt sync sau.
