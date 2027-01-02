---
id: VER-P11
spec: SPEC-P11
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P11

> Rà soát T-P11-17 bao phủ 24/24 AC. T-P11-16 còn Partial (PR #639). Kết quả từ unit test, dữ liệu tổng hợp và mock được ghi theo phạm vi đã kiểm. Các phép đo đầu-cuối và hai ca golden chưa đạt vẫn là điều kiện nghiệm thu.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P11-01 | REQ-P11-01 | TC-UNIT-PYR-001 | Các fixture nhỏ kiểm L1–L4 làm tròn lên, box 2× linear so với f64 và không giữ L0 trong pyramid. Ca 6000×4000 chỉ kiểm kích thước L4. Test WGSL dùng sai số ≤ 1e-3 × max(1, giá trị) do RGBA16F, chưa xác nhận ngưỡng tuyệt đối trên miền HDR. DX12 chưa chạy. Chờ kiểm cấp phát của preview thật ở zoom < 100 % (T-P11-21). | PR #130: `cargo test -p literaw-core --test pyramid` 4/4 (llvmpipe và RTX 5070 Ti Vulkan). |
| AC-P11-02 | REQ-P11-02, -03 | TC-PERF-PYR-001, TC-PERF-PYR-002 | Một phần (T-P12-15): đã đo luồng mở ảnh thật (`dev_open_image`, bản release) trên Windows M-A (RTX 5070 Ti, AMD iGPU, WARP) với DNG không nén tổng hợp (§2.4). Sau khi gộp T-P03-25 và tối ưu N04/GPU lười, khung đầu L3 đạt **461 ms** (Bayer 24 MP), **842 ms** (X-Trans 40 MP, trước: 172,2 s — 204×), **1.103 ms** (Bayer 61 MP) trên RTX 5070 Ti DX12 (đều trong NFR-001/002 và Q-P11-01 trên M-A); khung cuối L2 mất **3,46 / 7,19 / 7,87 s** do N04 toàn khung chạy CPU. Cần đo ảnh nhúng, bộ RAW nén từ máy ảnh trên Tier B và hiển thị WebView thật (T-U04-13). | Spike T-P11-01 (PR #128); `cargo test --release -p literaw-app --test open_nonblocking open_to_first_frame -- --nocapture`; Windows release: `open_image_ipc -- --ignored --exact --nocapture speed::report` (§2.4). |
| AC-P11-03 | REQ-P11-04 | TC-INT-PYR-001 | Đạt một phần (T-P11-04, T-P11-18): decode giả 2 s, 10 patch mỗi lệnh ≤ 50 ms, khung đầu ở version 10, chuỗi `loading → rendering → idle → refining → idle`; decode lỗi → đúng 1 `dev://open-failed` (không kèm `detail`), không `render-state` sau đó; hủy → không `open-failed`. T-P11-20: `dev_open_image` qua IPC (mock runtime) với DNG tổng hợp 64×48 giải mã bằng LibRaw thật cho L3 rồi L2 `final`; `dev_set_params` cho khung mới đúng `paramsVersion`; tệp hỏng → đúng 1 `dev://open-failed`, ảnh khác vẫn mở được; đóng khi đang nạp thì luồng render kết thúc dù còn lệnh giữ session; đóng ảnh thì cache node của session về 0. `lib_list_images` đã có; test decode giả chỉ đọc danh sách session. **Chưa có:** đo với `lib_list_images` chạy song song, tệp RAW thật từ máy ảnh | `cargo test -p literaw-app --test open_image_ipc` 8/8; `cargo test -p literaw-app --test open_nonblocking` 5/5 (1 ignored: timing); `cargo test -p literaw-core --lib pyramid` |
| AC-P11-04 | REQ-P11-05 | TC-E2E-PYR-001 | Component crossfade có 5 ca Vitest. Chờ T-U04-13 để đo trace canvas, độ lệch kích thước, thời gian chuyển cảnh và ΔE00 trên 30 ảnh từ 6 hãng. | `pnpm -C ui exec vitest run --configLoader runner tests/develop/crossfade.test.ts`. |
| AC-P11-05 | REQ-P11-06 | TC-UNIT-PIPE-005, TC-UNIT-PYR-002 | Đạt | T-P11-03: `cargo test -p literaw-core --test level_table` 4/4 (bảng 99 hàng lưới + bảng tay; WSL, llvmpipe không dùng) |
| AC-P11-06 | REQ-P11-07, -08 | TC-PERF-PYR-003, TC-INT-PYR-002 | Đạt phần core với lưới cố định 512², tối đa 2 tile đang xử lý, LRU 64 tile, đọc lại khung GPU xác nhận L1 lấp vùng thiếu và `is_final` khi đủ L0. Smoke 61MP đo ở §2. Còn thiếu đo từ thao tác đến hiển thị trên Tier B. | `cargo test -p literaw-core --test viewport` và `cargo test -p literaw-core --test viewport -- --ignored --nocapture` |
| AC-P11-07 | REQ-P11-09 | TC-INT-PYR-003 | Đạt phần core. 12/40 tile trong viewport được yêu cầu render trước, 28 tile cũ chờ pan vào viewport. Bỏ kết quả trả về từ version cũ và chuyển node bẩn N08 cho tile từ revision liền trước. | `cargo test -p literaw-core --test viewport refreshes_only_twelve_visible_tiles_and_discards_late_results` |
| AC-P11-08 | REQ-P11-10 | TC-UNIT-PYR-003, TC-INT-PYR-004 | Công thức và các mốc RAM/VRAM khớp contract. Sai số ±5 % so với allocator chỉ được kiểm với 4 buffer thử. App khởi tạo ledger cho 24MP theo dự phòng Tier C và tạo lại ngân sách khi đổi GPU. Còn thiếu hạch toán cấp phát và phép đo working set/VRAM của ảnh thật (§2). | T-P11-06 (PR #161): `cargo test -p literaw-core --test memory_budget` 7/7 + `--lib memory` 2/2 trên WSL và Windows (DXGI đọc VRAM RTX 5070 Ti). |
| AC-P11-09 | REQ-P11-11 | TC-INT-PIPE-015, TC-INT-PYR-005 | Đạt một phần (T-P11-07, T-P11-10): thang + phục hồi 70 %/10 s + event một lần (core), app ánh xạ sang `DevDegraded`; bậc 3 thu tile 100 % từ 512²→256² và giảm sức chứa cache (64→32, không ít hơn số tile đang thấy; tắt prefetch), phục hồi khi ngân sách trở lại. **Chưa làm:** nối vào EditSession và export dưới áp lực VRAM thật | `cargo test -p literaw-core --test degrade --test viewport_degrade`; `cargo test -p literaw-app --test low_vram` |
| AC-P11-10 | REQ-P11-12 | TC-INT-PYR-006 | Đạt một phần (T-P11-08): LRU, autosave trước khi giải phóng (ghi lỗi → giữ lại), giữ params + L4, xoá cache GPU của session. **Chưa có:** đo VRAM thật ≥ 90 %, thời gian quay lại L2; chưa nối vào app (`SessionBuffers` chưa có bản thật) | `cargo test -p literaw-app --test residency` 3/3 |
| AC-P11-11 | REQ-P11-13 | TC-PERF-PYR-004, TC-UNIT-PYR-004 | TC-UNIT-PYR-004 kiểm pool đổi từ 4 xuống 2 luồng; app áp dụng thay đổi settings theo TC-INT-SET-006. Chế độ tự động hiện dùng số luồng logic trừ 1, khác yêu cầu lõi vật lý. Còn thiếu kiểm Low→High trên khung kế tiếp và đo p95 ≤ 33 ms trên Iris Xe sau T-P11-21. | `cargo test -p literaw-core --lib exec::threads::tests`; `cargo test -p literaw-app --bin literaw-app threads_setting_resizes_pool`. |
| AC-P11-12 | REQ-P11-14 | TC-UNIT-PIPE-004, TC-UNIT-PYR-005 | Đạt | `tile_plan_prop` 6/6 trên WSL. Proptest 1.000 cấu hình kiểm phủ kín, không chồng lấn, thứ tự dải và halo bội 16. Ca cố định gồm 102MP, 61MP, 24MP và 6001×3999. Kiểm thêm 200 cấu hình ánh xạ ngược N17, halo nguồn khi thu nhỏ và vùng nguồn của thao tác heal. |
| AC-P11-13 | REQ-P11-15, -17 | TC-INT-PIPE-009, TC-GOLD-PYR-001 | Đạt phần lấy mẫu L3 của TC-GOLD-PYR-001(b) trên dữ liệu tổng hợp. TC-INT-PIPE-009 (T-P11-13): xuất tile 256/512/1024 qua N01, RCD, N17, N18 khớp toàn khung 0 LSB 16-bit trên mosaic tổng hợp 1500×1301; so với CPU ΔE00 max 0,0035. T-P11-19 (CHG-0085): `DevelopExecutor` + `DevelopTileSource` nối chuỗi CPU N04N..N16 → `TileExporter` (N17/N18) trên ảnh tổng hợp 256×192: tile 128 vs toàn khung đạt ΔE00 max ≤ 0,1 (cục bộ: exposure, curve, sharpen, HSL, crop/rotate) và ΔE00 p99 ≤ 0,3 (có N08 bilateral dùng chung lưới toàn ảnh), khớp CPU toàn khung ΔE00 p99 ≤ 0,3. T-P11-21 (CHG-0085): chuỗi GPU preview `DevelopGpu` (N05–N13, N17, N18 một lần submit + một lần readback, đọc tham số chung từ `DevelopExecutor::gpu_frame`) đạt TC-INT-PIPE-005 so với CPU trên 10 kịch bản (mặc định, WB+EV, tone, curve, presence texture/clarity, sharpen, HSL+grading+skin_protect, hình học bilinear/Lanczos3, đủ chuỗi): ΔE00 p95 ≤ 0,284 (ngưỡng ≤ 0,5), SSIM ≥ 0,9996 (ngưỡng ≥ 0,995); node chưa có WGSL (dehaze, denoise có model, LUT, WorkingRgb, ICC, mask/retouch/effects/heal) tự lùi về CPU. Kiểm chứng bộ G-PYR RAW và các node chưa nối (§6.1) còn mở. T-P05-34: cả bảy ca N10 có tile 512² / 1024² khớp toàn khung từng bit ở 16-bit. T-P11-16: G-PYR tổng hợp, 4 ảnh ≥ 800 px, tile 512 vs 1024 lệch 0 LSB 16-bit. | `cargo test -p literaw-core --test tile_export tiles_match -- --nocapture` 2/2; `cargo test -p literaw-core --test global_passes -- --nocapture` 3/3; `cargo test -p literaw-core --test develop_chain -- --nocapture` 7/7; `cargo test -p literaw-core --test develop_chain presence_export_tiles_match_full_frame -- --nocapture`; `cargo test -p literaw-gpu --test develop_parity -- --nocapture` 3/3 (WSL, llvmpipe); `cargo test -p literaw-testkit --test pyramid_golden` |
| AC-P11-14 | REQ-P11-16 | TC-INT-PYR-007, TC-PERF-PYR-005 | Đạt phần thứ tự và bộ nhớ (T-P11-13): 102MP tổng hợp 16-bit, 108 tile, mỗi hàng đúng 1 lần, VRAM đỉnh 238 MB, RAM thêm 160 MB (N01, RCD, N17, N18, halo 128). **Chưa có:** mức dùng GPU ≥ 70 % trên dGPU, đồ thị node đầy đủ | `cargo test -p literaw-core --test tile_export -- --nocapture` 7/7 (WSL, llvmpipe) |
| AC-P11-15 | REQ-P11-18 | TC-GOLD-PYR-002, TC-INT-PIPE-010 | T-P05-34, Vulkan llvmpipe: cả 12 ca G-PYR tổng hợp đạt ΔE00 p95 ≤ 0,631, SSIM ≥ 0,99053 và L2 vs L0 ΔE00 mean ≤ 0,287. `pyr-06` giữ preset và ngưỡng, p95 8,487 → 0,550, SSIM 0,97882 → 0,99280, đã trở lại suite thường. DNG qua preview settled và job thật đạt p95 ≤ 0,6562 và SSIM ≥ 0,99876; xuất từ sidecar khớp từng byte. Chờ 12 RAW từ 6 hãng. | `cargo test -p literaw-testkit --test pyramid_golden -- --nocapture`; `cargo test -p literaw-app --test open_image_ipc presence_reaches_settled_preview_and_export -- --nocapture` |
| AC-P11-16 | REQ-P11-19 | TC-PERF-PYR-005 | **Chưa đạt** (T-P12-15 phần 2): sau khi chuyển N04, N04N và N05..N13 của export sang GPU qua `DevelopGpu`, đo lại `exp_start` bản release trên Windows M-A (§2.4 và `SPEC-P12/verification.md` §2.1): Bayer 24 MP warm **1,39 s** DX12 / **1,30 s** Vulkan (render-only 1,21 / 1,12 s) trên RTX 5070 Ti, **5,00 s** AMD iGPU DX12, **7,92 s** WARP; Bayer 61 MP TIFF16 warm **2,95 s** DX12 / **2,86 s** Vulkan (render-only 2,63 / 2,55 s) trên RTX 5070 Ti, **14,12 s** AMD iGPU DX12, **28,79 s** WARP; X-Trans 61 MP warm **3,79 s** Vulkan / **15,30 s** DX12 *(N04 lùi CPU do lỗi `mk_green_refine` DX12)*. Mốc dGPU ≤ 0,9 / 2,3 s vẫn vượt 0,22–0,33 s (render-only) do các lượt đọc-ghi RAM↔GPU giữa N04, N04N, lưới global và tile; WARP 61 MP vượt 24 s. Chưa đo Iris Xe, ảnh thật, preset "Cưới sáng". | `cargo bench -p literaw-core --bench export_render`; Windows release: `open_image_ipc -- --ignored --exact --nocapture speed::report` (§2.4) |
| AC-P11-17 | REQ-P11-20 | TC-INT-PYR-008 | Đạt ở tầng exporter trên llvmpipe (T-P11-13): 61MP, hủy ở tile 20/70, dừng sau 12 ms, `abort` đúng 1 lần, VRAM về mức trước export. Lỗi trả về là `PyrError::Cancelled`; ánh xạ `E_CANCELLED` ở job P12. Encoder thật chưa đo: hủy phải chờ `push_band` đang chạy | `cargo test -p literaw-core --test tile_export -- --nocapture` |
| AC-P11-18 | REQ-P11-21 | TC-INT-PIPE-014, TC-INT-PYR-009 | Trong kiểm thử lỗi giả lập, preview dựng lại L2 từ mosaic RAM, giữ generation và params, phát một `gpu_lost`. T-P11-21: `DevelopGpu` + `DevelopHost` nối vào `open_library_image`; hủy `wgpu::Device` giữa chừng (`device.destroy()`) không panic, loại bỏ thiết bị lỗi, phát `dev://degraded` và trả ngay khung CPU thay thế. Export qua lớp khôi phục gọi `restart` rồi dựng lại từ tile đầu; PNG khớp từng byte. Mất GPU lần nữa hoặc hủy xóa tệp tạm. Sink chậm vẫn nhận đủ 1.024 hàng. Chờ đo trên ảnh thật, reset trình điều khiển Windows (NFR-033) và nối export thật (T-P12-11). | PR #569 + T-P11-21, WSL Vulkan llvmpipe. `cargo test -p literaw-app --test device_lost` 3/3; `cargo test -p literaw-gpu --test develop_parity` 3/3; `cargo test -p literaw-app --test open_image_ipc` 10/10; `cargo test -p literaw-core --test tile_export`. |
| AC-P11-19 | REQ-P11-22 | TC-INT-PIPE-012, TC-GOLD-PYR-003 | **Chưa đạt** (T-P11-13, T-P11-16). 10 ảnh G-PYR tổng hợp: 2 lần cùng adapter giống từng byte 8-bit (llvmpipe; AMD iGPU Windows). AMD iGPU vs RTX 5070 Ti (Vulkan): max 1 LSB cả 10 ảnh. AMD iGPU vs WARP (DX12): **2 LSB** ở `pyr-05`, `pyr-08`, `pyr-11` (cả ba preset `local`), nên TC-GOLD-PYR-003 đỏ trên máy có WARP. CI Linux chỉ có một adapter nên không so chéo. Chưa có ảnh thật. | `cargo test -p literaw-core --test tile_export two_runs`; `cargo test -p literaw-testkit --test pyramid_golden` (WSL); Windows: `win-run T-P11-16 cargo --config "env.LIBRAW_NO_EXTERNAL='1'" test -p literaw-testkit --test pyramid_golden -- --nocapture` |
| AC-P11-20 | REQ-P11-23 | TC-INT-PYR-010 | Đạt với sink mock, `ChannelRaw` (T-P11-20) và vòng 3 slot `SharedBufferSink` + `probe_sink` (T-P11-21): header `LRPF` 32 byte, `gen` tăng dần, giải phóng slot khi `dev_frame_consumed` hoặc đóng phiên, `probe_sink` thử `SharedBuffer → ChannelRaw` và ghi lý do khi thiếu interface hoặc đặt `LITERAW_FORCE_NO_SHAREDBUFFER=1`; UI `openImage.ts` nhận cả `ChannelRaw` và `sharedbufferreceived` (`slot`). **Chưa có:** kiểm chạy thật trên WebView2 Windows và số đo thời gian tương tác trên GPU thật. | `cargo test -p literaw-app --lib session::frames` 3/3; `cargo test -p literaw-app --test frames_order` 5/5; `cargo test -p literaw-app --test open_image_ipc` 10/10; `pnpm -C ui exec vitest run --configLoader runner tests/develop/openImage.test.ts` 4/4 |
| AC-P11-21 | REQ-P11-24 | TC-INT-PYR-011 | Trong test, 50 yêu cầu thumbnail nhường ở biên pass, trả RGBA8 sRGB theo `edge`. Còn thiếu luồng thumbnail chỉnh sửa U02 thật và số đo suy giảm p95 slider ≤ 10 %. | `cargo test -p literaw-app --test thumb_priority`. |
| AC-P11-22 | REQ-P11-25, -26 | TC-PERF-PYR-006 | Chưa chạy (T-P11-08 chỉ kiểm logic trim sau 60 s không session bằng đồng hồ giả; chưa đo soak, working set) T-P11-16 thêm bài soak 500 vòng ở tầng pipeline (`tools/bench/p11_soak`), **chưa chạy**; luồng mở/đóng của app chưa nối. | `cargo test -p literaw-app --test residency`; `bash tools/bench/p11_soak/run.sh` |
| AC-P11-23 | REQ-P11-27 | TC-PERF-PYR-007 | **Chưa đạt** (T-P11-16): chỉ có điều kiện RAM/ngân sách và một ô prefetch sau feature `preview-prefetch`; **chưa có code sản phẩm gọi**, chưa đo 300 ms p95 (đường mở T-P11-20 đã có). | `cargo test -p literaw-app --lib prefetch` |
| AC-P11-24 | REQ-P11-28 | TC-UNIT-UI-003, TC-INT-PYR-012 | TC-INT-PYR-012 kiểm JSON từ ledger có số MiB theo hạng mục, không chứa đường dẫn. Lint `require-help-key` đạt cho các component zoom/chất lượng; các key P11 có đủ 4 trường vi/en (§4). TC-UNIT-UI-003 kiểm ba chế độ panel theo kế hoạch QA. Quét log/span đầu-cuối chờ TC-PERF-PYR-006. | `crates/literaw-app/tests/frames_order.rs::memory_stats_have_no_paths`. Phạm vi ESLint gồm `ZoomControls.svelte`, `Performance.svelte` và `Compare.svelte`. |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PYR-001…005, TC-INT-PYR-001…012, TC-GOLD-PYR-001…003, TC-PERF-PYR-001…007, TC-E2E-PYR-001.

## 2. Ngân sách

Các ngưỡng trong bảng phân hạng dùng đơn vị nhị phân theo `contracts/memory-budget.json`. Giới hạn cache preview trong REQ-P11-10 và giới hạn VRAM toàn luồng của NFR-018 được theo dõi riêng.

| Hạng máy (02_NFR, Định nghĩa phân cấp GPU) | Ngân sách cache preview trước khi trừ VRAM M02 | Session hiệu lực | Bằng chứng |
|---|---|---|---|
| Tier A, dGPU ≥ 8 GiB, RAM 16 GiB | 1,5 GiB (trần 45 % VRAM) | 1–3, mặc định 3 | TC-UNIT-PYR-003 đối chiếu trần dGPU và mốc session. Chưa đo working set/VRAM khi chỉnh ảnh trên Tier A. |
| Tier B, dGPU ≥ 4 GiB hoặc UMA, RAM 16 GiB (tối thiểu 8 GiB) | dGPU 4 GiB → 1,5 GiB. UMA → min(25 % RAM khả dụng, 1 GiB) | RAM < 12 GiB → 1. Từ 12 GiB → 1–3 | TC-UNIT-PYR-003 mô phỏng dGPU 4 GiB và UMA 8/16 GiB. Chờ đo đầu-cuối trên dGPU Tier B và Iris Xe. |
| Tier C, iGPU cũ hoặc WARP/CPU, RAM 8 GiB | UMA dùng cùng công thức (ví dụ 2 GiB khả dụng → 512 MiB). Khi thiếu thông tin adapter, dùng mức dự phòng Tier C. | 1 | TC-UNIT-PYR-003 kiểm công thức với UMA 8 GiB. Chờ kiểm RAM/VRAM và suy giảm trong app trên máy 8 GiB (NFR-024). |

VRAM M02 được trừ sau khi áp trần, với sàn 0 byte (test giữ 300 MiB và ca vượt ngân sách). Mục tiêu RAM chỉnh ảnh ở mọi hạng là ≤ 800 MiB / 1,5 GiB / 1,8 GiB cho 24/61/102MP. NFR-016/017 đặt giới hạn working set < 1,5 GiB / < 2,5 GiB cho 24/61MP. Kiểm công thức chỉ xác nhận giá trị cấu hình. Cần Performance Counter cho RAM và allocator report cho VRAM trong luồng thật, gồm idle và soak 500 vòng.

| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-P11-01: phân rã mở 24MP (unpack/upload/binning/L3/L2/sink) | (tham khảo) | 24MP unpack + GPU: 293 ms (dGPU) / 317 ms (iGPU AMD), chưa gồm sink/IPC (§2.1) | M-A, không phải Tier B / Iris Xe | tham khảo |
| Ảnh nhúng hiển thị p95 | ≤ 300 ms | Chưa đo tới WebView | Tier B | Chờ T-U04-13 |
| Mở RAW → khung đầu 24MP / 61MP p95 | < 1,5 s / < 2,5 s | Windows M-A release (DNG tổng hợp, RTX 5070 Ti DX12): L3 đầu **461 ms** (24 MP) / **1.103 ms** (61 MP); L2 cuối **3,46 s** / **7,87 s** (§2.4). Chưa gồm giải nén RAW thật và WebView | M-A (không phải Tier B) | Đạt khung đầu L3 trên M-A; chờ Tier B & RAW thật |
| RAF X-Trans nén ≥ 40MP (X-T5) | ≤ 3,0 s p95 (Q-P11-01) | Unpack p95 1,291 s trên M-A (§2.2); mở DNG X-Trans 40 MP tổng hợp (không nén): L3 đầu **842 ms** (RTX 5070 Ti DX12) / **620 ms** (AMD iGPU DX12), L2 cuối **7,19 s** / **6,46 s** (§2.4) | M-A (cần Tier B) | Đạt khung đầu L3 (không nén) trên M-A; chờ RAF nén trên Tier B |
| Zoom 1:1 tile đầu / pan | ≤ 200 ms / ≥ 55 FPS | 29,5 ms p95 / 316,7 FPS p5 (30 lần tile đầu, 1.660 khung pan trong 5 s, Bayer 61MP tổng hợp, HQ + ghép GPU) | WSL Vulkan llvmpipe | Đã đo đến lúc GPU hoàn tất. Chờ đo trong app Tier B. |
| Slider Low trên iGPU p95 / Tier A | ≤ 33 ms Tier B / ≤ 60 ms Tier C / ≤ 16 ms Tier A (NFR-004) | Windows M-A release (khi GPU sẵn sàng, `dev_set_params` exposure → L3 / L2 cuối): **4 ms / 161 ms** (RTX 5070 Ti Vulkan 24 MP); **10–13 ms / 210–260 ms** (RTX 5070 Ti DX12 40–61 MP); **15–23 ms / 342–407 ms** (AMD iGPU DX12 40–61 MP). Khi DX12 đang biên dịch shader (~3 s) lùi CPU: 50–65 ms / 301–325 ms (§2.4) | M-A (không phải Iris Xe) | Đạt NFR-004 L3 trên M-A (khi GPU xong mở); chờ Iris Xe và đo tới WebView |
| VRAM toàn luồng 24MP / 61MP (NFR-018) | ≤ 1,5 GiB / ≤ 3 GiB | Ledger kiểm trên buffer thử | Tier B | Chờ đo luồng thật |
| RAM edit 24MP / 61MP / 102MP | ≤ 800 MiB / ≤ 1,5 GiB / ≤ 1,8 GiB (NFR-016/017: < 1,5 / < 2,5 GiB) | Windows M-A release (`open` + slider): **1.179 MiB** (24 MP, < 1,5 GiB NFR-016), **2.400 MiB** (40 MP X-Trans), **2.608 MiB** (61 MP, vượt 2,5 GiB NFR-017) (§2.4) | M-A | Đạt NFR-016 (24 MP); vượt nhẹ NFR-017 (61 MP) |
| Export render 24MP / 61MP | ≤ 0,9 / 2,3 s dGPU; ≤ 2,5 / 6,5 s Iris Xe; ≤ 9 / 24 s CPU | Windows M-A release (full pipeline, warm, phần 2): **1,39 s** (render-only 1,21 s) / **2,95 s** (2,63 s) RTX 5070 Ti DX12; **1,30 s** (1,12 s) / **2,86 s** (2,55 s) RTX 5070 Ti Vulkan; **5,00 s** / **14,12 s** AMD iGPU DX12; **7,92 s** / **28,79 s** WARP (§2.4, `SPEC-P12` §2.1) | Windows M-A | **Chưa đạt** dGPU ≤ 0,9 / 2,3 s (vượt 0,22–0,33 s render-only); WARP đạt 24 MP, vượt 61 MP; chưa đo Iris Xe |
| Export VRAM đỉnh (102MP) | ≤ 0,45 GB | 0,238 GB (tổng hợp; N01, RCD, N17, N18) | WSL Vulkan llvmpipe | Đạt; chờ đo Tier B |
| RAM thêm khi export 102MP | ≤ 400 MiB ngoài mosaic | 160 MB (test tổng hợp, sink giả, N01/RCD/N17/N18) | WSL Vulkan llvmpipe | Đạt trong test. Chờ encoder thật |
| Hủy export | ≤ 200 ms | 12 ms (sink giả) | WSL Vulkan llvmpipe | Đạt; chờ đo với encoder thật |
| Device lost phục hồi | < 3 s | 51,55 µs (mosaic 32×24, giả lập tạo lại device) | WSL | Chờ đo NFR-033 với preview thật và reset trình điều khiển Windows |
| Soak 500 mở/đóng | RAM tăng < 5 % từ vòng 10, VRAM về nền ±32 MiB | Đã có harness tầng pipeline. Chưa có số đo | Tier B | Chờ luồng mở/đóng thật và quét log |
| RAM idle sau 60 s không session | < 400 MiB | Test đồng hồ giả kiểm trim | Tier A/B/C | Chờ đo working set của app |

### 2.1 Spike T-P11-01 (2026-12-19)
Máy M-A: Ryzen 9 9950X3D, 32 GB, RTX 5070 Ti và iGPU AMD Radeon của CPU, Windows 10.0.26300, DX12. **Không có máy Tier B hay Iris Xe**: M-A mạnh hơn Tier B; iGPU AMD không thay được số Iris Xe. Mã và JSON thô: nhánh `spike/p11-open` (`spike/p11-open/`, không merge `main`). Trung vị (ms); unpack n=10, GPU n=20 sau 1 lần khởi động; đọc đĩa, khởi tạo GPU/shader và cấp phát texture không tính.

LibRaw 0.22.3 như cấu hình repo (OpenMP tắt); ô GPU ghi `dGPU / iGPU`:

| Ảnh (kích thước raw) | unpack | upload mosaic | bin + L1…L4 | đồ thị giả L3 | đồ thị giả L2 | readback L2 RGBA8 | tổng GPU | unpack + GPU |
|---|---|---|---|---|---|---|---|---|
| Z6 II 24MP NEF nén (6064×4040) | 288 | 2,4 / 11 | 0,3 / 6,0 | 0,2 / 1,9 | 0,3 / 6,8 | 1,0 / 2,4 | 4,3 / 28 | 293 / 317 |
| X-T5 40MP RAF nén (7872×5196) | 1282 | 19 / 94 | 0,5 / 8,5 | 0,3 / 1,9 | 0,4 / 5,8 | 1,4 / 3,2 | 22 / 113 | 1304 / 1395 |
| A7R IV 61MP ARW nén (9600×6376) | 173 | 14 / 67 | 0,6 / 15 | 0,3 / 4,5 | 0,5 / 16 | 2,3 / 6,5 | 18 / 108 | 191 / 281 |
| A7R IV 61MP ARW không nén | 78 | 15 / 59 | 0,6 / 14 | 0,3 / 4,2 | 0,5 / 16 | 2,4 / 6,0 | 19 / 98 | 97 / 177 |

p95 đáng chú ý: unpack 24MP 339; unpack 61MP nén 269; upload X-T5 trên iGPU 175 (tổng GPU 194).

**Kết luận phân rã plan §2.2 (24MP):** unpack 288 (≤ 600), upload 2–11 (≤ 40), binning + pyramid 0,3–6 (≤ 20), L3 ≤ 2 (≤ 40), L2 ≤ 7 (≤ 150) đều trong ngân sách **trên M-A**. Giới hạn:
- Đồ thị L3/L2 là 5 kernel giả (exposure, tone, 2 lần lọc 5×5, saturation), nhẹ hơn pipeline thật: chỉ là cận dưới.
- Sink chưa đo end-to-end trong spike (chỉ readback). Theo F02 (M-A, 2560×1440, các chặng p95 đo riêng): C1 readback + encode + decode + upload ≈ 44 ms (> 30); B readback + copy + publish→release ≈ 20 ms. Cộng chặng p95 chỉ là ước lượng.
- Ảnh nhúng, IPC/khởi tạo session và demosaic L0 nền không đo.
- Upload trên iGPU tăng mạnh theo MP (59–94 ở 40–61MP; p95 tới 175), là chặng GPU lớn nhất.
- X-Trans binning 1/3 rồi box 2× cho L2 = **1/6** (X-T5: 1312×866), không phải 1/4 như Bayer: nhỏ hơn viewport 2560 px. REQ-P11-03 vẫn quy định khung L2. Ghi nhận kích thước và kiểm ở buổi đo Tier B.

### 2.2 Ghi chú Q-P11-01 (RAF X-Trans nén ≥ 40MP)
| X-T5 unpack | trung vị | p95 |
|---|---|---|
| OpenMP tắt (hiện tại) | 1282 | 1291 |
| OpenMP bật, không giới hạn luồng | 167 | 169 |
| OpenMP bật, `OMP_NUM_THREADS=4` (n=10) | 499 | 503 |

- Giữ ngưỡng **≤ 3,0 s p95 tới khung pipeline đầu**, ảnh nhúng **≤ 300 ms p95**, theo CHG-0020. Số unpack trên M-A chưa đủ để xác nhận AC-P11-02. `OMP_NUM_THREADS=4` trên 9950X3D không đại diện cho Tier B.
- OpenMP là kết quả spike. Áp dụng vào bản phát hành cần task riêng kiểm bit mosaic, tương tác với `performance.threads`, license/DLL và installer.
- Bin của OpenMP không đổi tổng thể các ảnh khác (24MP 321 so với 288, trong mức nhiễu; 61MP nhanh hơn 8–30 %). Chưa so bit mosaic giữa hai bản build.

### 2.3 Chuỗi mở ảnh T-P11-04 (2026-12-22)
WSL trên máy M-A, bản release, n=10, mosaic Bayer tổng hợp, `render` rỗng. Không phải Tier B.

| Bước (span `open{session, step, ms}`) | 24MP (6000×4000) | 61MP (9600×6376) |
|---|---|---|
| `open_image` trả về | 0,17 ms | 0,17 ms |
| Mosaic → L1…L4 trên CPU (thuộc `step=decode`) | 267 ms | 683 ms |
| Mở → khung đầu, trung vị / max | 267 / 299 ms | 683 / 704 ms |
| Unpack LibRaw, đồ thị L3/L2, sink, IPC | chưa đo | chưa đo |

- Half-size chạy CPU (`halfsize_cpu`) nên **vượt xa** ngân sách 20 ms của plan §2.2 (tính cho GPU). App chưa có `wgpu::Device` và `halfsize.wgsl` chưa có host.
- Span `step=first_frame` / `final_frame` đã có, nhưng số chỉ có nghĩa khi `render` là đồ thị thật.

### 2.4 Mở ảnh, thanh trượt và xuất ảnh thật trên GPU Windows (T-P12-15, 2027-01-01)
Máy M-A (Windows host, Ryzen 9 9950X3D, RTX 5070 Ti Tier A, AMD Radeon iGPU Tier C, WARP Tier C), bản `--release`, DNG không nén tổng hợp qua `dev_open_image` + `dev_set_params` + `ChannelRaw` (`open_image_ipc --ignored --exact --nocapture speed::report`, không có WebView), chỉnh sửa thông thường (`exposure +0,3`, `tone`, `clarity +10`, `vibrance +15`, `denoise.chroma=25` mặc định). Thời gian L2 cuối của thanh trượt đã bao gồm 150 ms debounce settle.

| Ảnh (kích thước) | Adapter (Backend) | Mở GPU (`DevelopGpu`) | Mở → L3 đầu | Mở → L2 cuối | Slider `exposure` (L3 / L2) | Slider `denoise` (L3 / L2) | RAM đỉnh |
|---|---|---|---|---|---|---|---|
| Bayer 24 MP (6000×4000) — **Trước** | RTX 5070 Ti (DX12) | 8.600 ms | 6.369 ms | 7.255 ms | 104 / 514 ms *(CPU)* | — | — |
| Bayer 24 MP (6000×4000) — **Sau** | RTX 5070 Ti (DX12) | 3.240 ms | **461 ms** | **3.459 ms** | 52–65 / 319–325 ms *(CPU khi DX12 đang mở)* | 91 / 470 ms | **1.179 MiB** |
| Bayer 24 MP (6000×4000) — **Sau** | RTX 5070 Ti (Vulkan) | **889 ms** | **630 ms** | **2.878 ms** | **4 / 161–169 ms** *(GPU)* | **44 / 281 ms** | **1.159 MiB** |
| Bayer 24 MP (6000×4000) — **Sau** | AMD Radeon iGPU (DX12) | 2.757 ms | **449 ms** | **3.413 ms** | 52–58 / 301–319 ms *(CPU khi DX12 đang mở)* | 246 / 530 ms | **1.501 MiB** |
| Bayer 24 MP (6000×4000) — **Sau** | WARP (Warp) | 2.820 ms | **453 ms** | **3.629 ms** | 50–57 / 296–309 ms *(CPU)* | 11.805 / 12.110 ms *(GPU timeout → CPU)* | **1.288 MiB** |
| X-Trans 40 MP (7728×5152) — **Trước** | RTX 5070 Ti (DX12) | 8.600 ms | 172.233 ms | 172.884 ms | — | — | — |
| X-Trans 40 MP (7728×5152) — **Sau** | RTX 5070 Ti (DX12) | 3.185 ms | **842 ms** | **7.188 ms** | **10–11 / 210–229 ms** *(GPU)* | **67 / 381 ms** | **2.400 MiB** |
| X-Trans 40 MP (7728×5152) — **Sau** | AMD Radeon iGPU (DX12) | 2.817 ms | **620 ms** | **6.457 ms** | **15–16 / 342–352 ms** *(GPU)* | **58 / 456 ms** | **2.537 MiB** |
| Bayer 61 MP (9504×6336) — **Sau** | RTX 5070 Ti (DX12) | 3.016 ms | **1.103 ms** | **7.870 ms** | **12–13 / 248–260 ms** *(GPU)* | **68 / 517 ms** | **2.608 MiB** |
| Bayer 61 MP (9504×6336) — **Sau** | AMD Radeon iGPU (DX12) | 2.870 ms | **988 ms** | **7.014 ms** | **23 / 401–407 ms** *(GPU)* | **82 / 608 ms** | **2.748 MiB** |

**Điểm nghẽn chính còn lại ở preview/mở ảnh (đề xuất hạng mục tiếp theo):**
- **Mở → L2 cuối (3,46–7,87 s):** 67–72 % nằm ở `demosaic_l0` chạy CPU (2,33 s ở Bayer 24 MP, 5,17 s ở X-Trans 40 MP, 5,25 s ở Bayer 61 MP) + `noise.estimate` (0,24–0,61 s). Chuyển N04 sang GPU sẽ kéo L2 cuối xuống < 1 s.
- **Khởi tạo DX12 (~2,8–3,2 s khi rảnh, ~5–6 s khi tranh CPU với N04):** dù đã biên dịch lười `color_base`/`output`/`presence` (giảm từ 8,6 s xuống 3,2 s), các pipeline còn lại của `DevelopGpu::open` (`BilateralTone`, `MegaPass`, `Sharpen`, `Warp`) vẫn tốn ~3 s biên dịch DXIL trên DX12 (Vulkan chỉ 0,89 s), khiến vài giây đầu sau khi mở ảnh 24 MP phải lùi CPU (52 ms L3 thay vì 4–13 ms GPU). Cần khởi động `DevelopHost` từ lúc mở ứng dụng hoặc bật cache DXIL/pipeline.
- **Slider `denoise` (44–82 ms L3, 281–608 ms L2):** `N04N` vẫn chạy CPU trước khi tải lên GPU (`gpu_camera_input`), nên đổi thanh trượt denoise tốn 130–290 ms ở L3+L2.
- **WARP:** khung GPU đầu tiên ở `denoise` chạm ngưỡng timeout chờ submit (~11,8 s) rồi tự lùi về CPU an toàn; với WARP nên ưu tiên trực tiếp CPU cho preview thay vì mở `DevelopGpu`.
- **Xuất ảnh thật (`exp_start`, T-P12-15 phần 2, 2027-01-02):** chuyển N04, N04N (dải tile tại chỗ) và N05..N13 (lưới bilateral/clarity theo tile + encode thẳng vào `TileExporter`) sang GPU giúp Bayer 24 MP JPEG warm giảm **8,53 → 1,39 s** DX12 (**1,30 s** Vulkan, RAM **1.092 / 1.044 MiB**), Bayer 61 MP TIFF16 warm giảm **22,41 → 2,95 s** DX12 (**2,86 s** Vulkan, RAM **2.268 / 2.267 MiB**), X-Trans 61 MP TIFF16 warm giảm **31,10 → 3,79 s** trên Vulkan (RAM **2.295 MiB**). Còn chưa đạt: ngưỡng render dGPU ≤ 0,9 / 2,3 s (thực đo 1,21 / 2,63 s DX12; 1,12 / 2,55 s Vulkan do 3 lượt đọc-ghi RAM↔GPU giữa các chặng), X-Trans trên DX12 (lỗi pipeline `mk_green_refine` buộc N04 lùi CPU), và N04N GPU trên AMD iGPU chậm hơn CPU. Xem bảng đầy đủ trong `SPEC-P12-export-encoders/verification.md` §2.1.

## 3. Golden/Ảnh
| Bộ | Tiêu chí | Kết quả |
|---|---|---|
| Tile vs full — chỉ node cục bộ | ΔE00 max ≤ 0,1 | Đạt trên fixture tổng hợp của T-P11-19. Chờ bộ golden RAW và luồng thật (§1, AC-P11-13). |
| Tile vs full — có node global | ΔE00 p99 ≤ 0,3; không đường nối | Đạt trên fixture N08 bilateral và bảy ca N10 của T-P05-34. Chờ bộ golden RAW. |
| Tile 512² vs 1024² | ±1 LSB 16-bit | 0 LSB trên 4 ảnh G-PYR tổng hợp (PR #639) và bảy ca N10 của T-P05-34. |
| Preview L2 vs export (G-PYR 12 ảnh) | ΔE00 p95 ≤ 1,0; SSIM ≥ 0,98 | 12/12 ảnh tổng hợp đạt (T-P05-34). Chờ bộ golden RAW. |
| L2 vs L0 thu nhỏ | ΔE00 mean ≤ 1,0 | ≤ 0,29 trên cả 12 ảnh tổng hợp. |
| Cùng adapter / khác adapter | bit-identical / ±1 LSB 8-bit | Lặp lại cùng adapter khớp từng byte. AMD iGPU ↔ RTX 5070 Ti đạt. AMD iGPU ↔ WARP lệch 2 LSB trên 3/10 ảnh (§1, AC-P11-19). |

## 4. i18n / Tooltip / Guide / A11y

- Đã đối chiếu đủ `label`, `tooltip_short`, `tooltip_long`, `guide_anchor` trong vi/en cho `view.zoom.{fit,fill,actual,double,in,out,menu}` và `common.settings.performance.{preview_quality,threads,max_sessions}`.
- Kiểm component xác nhận 150 ms, trạng thái tải `aria-live="polite"` và xử lý `prefers-reduced-motion`. Kiểm trên canvas thật chờ T-U04-13.

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 2, 3.1, 3.4, 4, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
Chín câu hỏi Q-P11-01…09 đã đóng trong CHG-0020. Bảng dưới đây ghi các quyết định áp dụng cho nghiệm thu.

| Câu hỏi | Quyết định | Theo dõi |
|---|---|---|
| Q-P11-01 | Giữ ≤ 3,0 s p95 tới khung đầu cho RAF X-Trans nén ≥ 40MP và ≤ 300 ms p95 cho ảnh nhúng. | Đo riêng trên Tier B và ghi cả kích thước L2 sau binning 1/3 và box 2×. |
| Q-P11-02 | Crossfade 120–200 ms, không nháy, lệch ≤ 1 px CSS. ΔE00 ảnh nhúng↔render dùng để báo cáo. | Chờ trace canvas và bộ 30 ảnh (AC-P11-04). |
| Q-P11-03 | Thêm trạng thái `loading` qua CHG-0038. | Đã có test thứ tự sự kiện (T-P11-18). Chờ kiểm IPC → WebView. |
| Q-P11-04 | Tile so với toàn khung đạt ΔE00 max ≤ 0,1 cho node cục bộ và p99 ≤ 0,3 khi có node global. | Đã kiểm N10 theo tile trên fixture. Chờ golden RAW (AC-P11-13). |
| Q-P11-05 | Dùng DXGI trên Windows và dùng ngân sách bảo thủ khi thiếu thông tin adapter. | Test khởi tạo ngân sách ở PR #161. Chờ xác nhận cấp phát thật theo hạng máy. |
| Q-P11-06 | Giới hạn hiệu lực một session dưới 12 GiB RAM, mặc định lưu 3. | Test kiểm biên 12 GiB. Chờ đo giải phóng VRAM và thời gian quay lại L2. |
| Q-P11-07 | Dùng anchor hướng dẫn hiện hữu cho zoom và hiệu năng. Anchor chuyên biệt thuộc U06. | Key vi/en đã có (xem §4). |
| Q-P11-08 | Phím zoom do U04 sở hữu, P11 định nghĩa tool key. | Chờ kiểm phím trong canvas thật (T-U04-13). |
| Q-P11-09 | Resize tuyến tính gộp vào N17, N19 xử lý sharpen đầu ra. | Đã kiểm ánh xạ tile N17. Kiểm thêm với job xuất thật (T-P12-11). |

**Điều kiện nghiệm thu còn mở.** CHG-0085 giao luồng mở ảnh và ChannelRaw cho T-P11-20 (đã merge, PR #608; xem §6.2), preview GPU và SharedBuffer cho T-P11-21 (xem §6.3), canvas cho T-U04-13 (đã merge, PR #634), job xuất thật cho T-P12-11. Dùng các luồng đó để đo Tier A/B/C trên máy Windows có GPU thật, soak và quét log đầu-cuối. AC-P11-15 đạt trên G-PYR tổng hợp và chờ tập RAW thật. AC-P11-19 còn mở với WARP. T-P11-17 hoàn thành rà soát bằng chứng và lý do hoãn. Ký duyệt vẫn chờ người phụ trách (§7).

Việc theo dõi khác: đồng bộ NFR-001/FR-006/`02_IMAGE_PIPELINE` §3 ở đợt sync tài liệu.

- T-P11-04 còn thiếu, vì phần phụ thuộc chưa có:
  - Command `dev_open_image` và decode LibRaw thật: xong ở T-P11-20 (§6.2).
  - `literaw://preview` chưa có handler (T-U02-07); `render` thật và `PreviewSink`: xong ở T-P11-20.
  - `render-state 'loading'` và `dev://open-failed` (CHG-0038): xong ở T-P11-18; emit ra webview từ T-P11-20.
- X-Trans: L2 dựng từ half-size 1/3 là 1/6 cảm biến (§2.1), nên khung `final` ở L2 nhỏ hơn viewport 2560 px. Theo REQ-P11-03 vẫn phát L2; cần quyết định có dùng L1 cho X-Trans không.

### 6.1 Trạng thái nối node trong `DevelopExecutor` (T-P11-19, CHG-0085)
Preview (`PreviewPyramid` → RGBA8 sRGB) và export (`DevelopTileSource` → `TileExporter`) cùng gọi `DevelopExecutor::run_pre_n17`, chạy các node CPU theo thứ tự topo của `NODE_REGISTRY`. `crates/literaw-core/tests/develop_chain.rs` kiểm thử tích hợp 7/7 ca trên WSL llvmpipe. Trong `literaw-app`, preview gọi từ T-P11-20 (`session::open::open_library_image`); export chờ T-P12-11.

| Kiểm thử của T-P11-19 | Kết quả trên dữ liệu tổng hợp |
|---|---|
| TC-INT-PYR-013 | Params mặc định cho RGBA8 khớp từng byte khi gọi từng node. Đổi exposure, HSL và crop cho kết quả đúng hướng. |
| TC-INT-PIPE-009, TC-GOLD-PYR-001, TC-GOLD-PYR-002 | Tile khớp toàn khung và preview L2 khớp export thu nhỏ trong các ngưỡng ở AC-P11-13 và AC-P11-15. |
| TC-INT-PYR-008 | Hủy giữa chuỗi dừng các node preview phía sau và dừng yêu cầu tile export. |

Các node đã nối đầy đủ trong chuỗi CPU là `N07` (`ExposureNode`), `N08` (`ToneNode`, lưới bilateral theo CHG-0076; export nhiều tile dùng chung `BilateralGrid` toàn ảnh qua `prepare_bilateral_grid` + `run_bilateral_tile`), `N09` (`CurveNode`), `N10D` (`SharpenNode`), `N11` (`HslNode`) và `N12` (`GradingNode`). Preview chạy `N17` và `N18` bằng `warp_cpu` và `OutputNode`. Export chạy hai node này bằng các pass GPU `Warp` và `Output` của `TileExporter`.

**Danh sách mọi node chưa nối (hoặc mới nối một phần) trong `DevelopExecutor`:**

| Node | Trạng thái | Hành vi khi khác trung tính | Phần còn thiếu |
|---|---|---|---|
| `N00` Decode | Đầu vào mosaic hoặc ảnh tuyến tính do caller cung cấp | N/A | Mở ảnh: xong ở T-P11-20. Còn job xuất (T-P12-11) |
| `N01` BlackWhiteCfaNorm | Chạy trước chuỗi chung trong `build_from_mosaic` (preview) và `DemosaicNode` (`ExportSource::Raw`); nguồn tuyến tính đã qua bước này nếu là RAW | N/A | Mở ảnh: xong ở T-P11-20. Còn job xuất (T-P12-11) |
| `N02` LensVignetting | **Đã nối (T-P10-20)** | Bỏ qua khi không có `VignetteModel` trong `GeomMap::lens` hoặc `lens.enable == false` / `lens.vignette == 0` | Chạy trên CPU, trên CFA sau N01 và trước demosaic: `build_from_mosaic_with_vignette` (preview CPU và GPU) và `DemosaicNode::with_vignette` (export) |
| `N04` DemosaicHighlight | Preview nhận pyramid đã demosaic; `ExportSource::Raw` chạy `DemosaicNode` trước chuỗi chung | `build_from_mosaic` dùng half-size nên bỏ qua giai đoạn H (`hl_reconstruct`); nguồn tuyến tính giữ kết quả demosaic đã nhận | Mở ảnh dùng half-size (T-P11-20). Còn job xuất (T-P12-11) và demosaic đầy đủ cho L0 |
| `N04N` Denoise | Nối một phần (`DenoiseNode` classic khi có `NoiseModel`) | Khi `noise_model == None` và `luma > 0 \|\| chroma > 0`: ghi `tracing::warn!` một lần (`node="N04N"`) và bỏ qua. Khi `mode == ai`: ghi `tracing::warn!` một lần và lùi về classic | Ước lượng/nạp `NoiseModel` trong luồng mở ảnh và backend AI denoise |
| `N04R` HealCloneRemove | **Chưa nối** | Bỏ qua khi `heal.ops` rỗng; ghi `tracing::warn!` một lần (`node="N04R"`) khi khác rỗng | Chưa có bộ thực thi CPU cho các thao tác heal/clone/remove (SPEC-M06) |
| `N05` WhiteBalance | Nối cho `SourceColor::Raw` (as_shot/custom/picker/auto, T-P05-35); một phần cho `WorkingRgb` | `SourceColor::Raw` + `wb.mode == auto` mà bên gọi chưa cấp thống kê (`set_auto_wb`): ghi `tracing::warn!` một lần và dùng as-shot (preview và xuất của app đều cấp). `SourceColor::WorkingRgb` + `wb.mode != as_shot`: ghi `tracing::warn!` một lần và chỉ bỏ kênh alpha | WB tương đối cho nguồn RGB |
| `N06` CameraToWorking | Nối đầy đủ cho `SourceColor::Raw`: ma trận, nén gamut, DCP và `LrProfile` (T-P04-22) | Khi `profile.id` không có trong kho cục bộ: preview ghi `tracing::warn!` một lần (`node="N06"`) và dùng ma trận camera; export của app từ chối ảnh (`E_INVALID_ARG`) | — |
| `N10` Presence | Nối preview CPU/GPU và export tile | Texture có halo tính theo cạnh dài và độ rộng kernel. Clarity dùng lưới toàn ảnh ở mức render. Dehaze dùng veil từ N09 ở mức phân tích chung, áp bằng CPU. | T-P05-34, AC-P11-13 và AC-P11-15. |
| `N13` LookLut | Nối `LookResolved` (`apply` & `apply_with_color_stack`) khi truyền `lut_loader` | Khi yêu cầu `film_sim`/`lut_id` với `amount != 0` mà không có `lut_loader` hoặc thiếu LUT: ghi `tracing::warn!` một lần (`node="N13"`) và bỏ qua LUT thiếu | Nối thư viện LUT (`LutLibrary`) và mask da AI (`A04`, hiện `mask_ai = None`) |
| `A01` AnalysisImage, `A02` FaceAnalysis, `A03` PersonParsing, `A04` MaskRefine, `A05` SceneSegmentation | **Chưa nối** vào luồng Develop | Bỏ qua bởi bộ thực thi chuỗi pixel (REQ-P02-31) | Nối luồng phân tích nền cung cấp mask A04 cho N13/N14/N15 |
| `N14` LocalAdjustments | **Đã nối** (CPU, T-M01-17) | Preview và export dùng chung α, guide trung tính, haze L3 và mô hình nhiễu; tile khớp toàn khung 0 LSB | Preview GPU chuyển CPU khi có mask hiệu lực. App chưa có nguồn plane AI nên export từ chối mask AI (SPEC-M01 §8) |
| `N15` RetouchLayers | **Chưa nối** | Bỏ qua khi `retouch.layers` rỗng; ghi `tracing::warn!` một lần (`node="N15"`) khi khác rỗng | Chưa có bộ thực thi lớp retouch hợp nhất đọc `retouch.layers` từ `literaw-retouch` |
| `N16` Effects | **Chưa nối** | Bỏ qua khi `grain`/`vignette`/`glow`/`halation` đều có `amount == 0`; ghi `tracing::warn!` một lần (`node="N16"`) khi khác 0 | Chưa có hiện thực CPU/GPU cho hiệu ứng grain, vignette, glow, halation |
| `N19` ExportSharpenResize, `N20` Encode | `export_only: true` (không chạy trong preview) | N/A | N19 gắn qua `ExportRender::post` (`OutputSharpenTilePost`), N20 qua `RowSink` (`literaw-io` / T-P12-11) |

### 6.2 Mở ảnh trong app (T-P11-20, CHG-0085)
`dev_open_image`, `dev_close_image`, `dev_set_viewport` đã đăng ký và chạy đường CPU + `ChannelRaw`. Chưa có mã UI nào gọi ba lệnh này; canvas nối ở T-U04-13, nên người dùng chưa thấy ảnh.

- UI phải gọi `dev_frame_consumed` `{sessionId, generation}` (`generation` = `gen` của khung) cho mọi khung nhận được, kể cả khung bỏ qua. Thiếu lệnh này thì khung sau không được gửi. Dùng lệnh thay cho sự kiện vì Tauri có thể làm mất sự kiện khi hai luồng cùng phát; `frames_keep_coming_while_other_threads_emit_events` tái hiện lỗi này.
- Mỗi khung là toàn ảnh ở một mức L1…L4, tối đa 32 MB; ảnh quá lớn lùi về mức thô hơn. `x, y, w, h` của `dev_set_viewport` mới được kiểm tra hợp lệ; zoom 100 % hiện L1 phóng to cho tới khi có tile L0 (REQ-P11-07).
- Mở lại ảnh đang mở sẽ đóng phiên cũ trước, để hai phiên không ghi đè sidecar của nhau.
- `SampleFrames`, `WbFrames`, `AutoToneFrames` được nạp ở mỗi khung settled. Auto WB (`WbFrame.auto`) có sau khung đầu tiên ở `wb.mode = auto` (T-P05-35); khung mặt cho Auto Tone chưa có. Mặt nạ clip luôn bằng 0 vì pyramid half-size chưa có bitmask của N04.
- Phản hồi `dev_open_image` không tách `masks` và `retouch` như `05_API_CONTRACTS` ghi; hai phần này nằm trong `params`, giống `dev_get_params`.
- Chưa nối: ảnh JPEG/TIFF (báo `dev://open-failed`), `NoiseModel`, `lut_loader`, giới hạn số phiên (`residency`), ledger bộ nhớ cho pyramid.
- Chưa đo: thời gian mở và kéo thanh trượt trên RAW thật, WebView2 trên Windows.

### 6.3 Chuỗi GPU và sink SharedBuffer (T-P11-21, CHG-0085)
- `DevelopGpu` (`crates/literaw-gpu/src/develop.rs`) chạy chuỗi N05–N13, N17, N18 bằng các node WGSL đã có (`ColorBase`, `BilateralTone`, `MegaPass`, `PresenceGpu`, `Sharpen::encode`, `Warp`, `Output`) trong một lần submit và một lần readback ở cuối (kèm tap N07/N08 ở khung `settled` cho `SampleFrames` và `AutoToneFrames`). `DevelopExecutor::gpu_frame` dựng chung toàn bộ uniform từ tham số CPU.
- Tự lùi về CPU khi: GPU chưa mở xong hoặc đã tắt sau 3 lỗi liên tiếp (`DevelopHost`, từ chối adapter phần mềm trừ khi người dùng chọn tường minh `warp`), khung vượt giới hạn thiết bị, mất thiết bị (`DevelopError::Lost` / lỗi wgpu → loại thiết bị, phát `dev://degraded`), hoặc có node chưa có WGSL trong chuỗi preview (`WorkingRgb`, N04N khi có `NoiseModel`, N10 dehaze ≠ 0, N13 LUT, N18 ICC LUT, N04R/N06 profile không có trong kho/N14/N15/N16).
- `SharedBufferSink` (`crates/literaw-app/src/session/frames.rs`) cấp vòng 3 slot × 26 MiB (78 MiB ≤ 80 MiB G5, header `LRPF` 32 byte dùng chung) qua WebView2 COM (`ICoreWebView2Environment12` / `ICoreWebView2_17`, `cfg(windows)`, BOM #23) theo thứ tự `probe_sink`: `SharedBuffer → ChannelRaw`. Đóng phiên giải phóng toàn bộ slot đang chờ. UI (`openImage.ts`, `frames.ts`) lắng nghe `sharedbufferreceived` và đọc theo `event.slot` rồi gọi `dev_frame_consumed`.
- **Chưa đo:** mọi số đo thời gian tương tác (mở ảnh, kéo thanh trượt, FPS, thời gian chuyển khung WebView2 SharedBuffer) trên máy Windows có GPU thật (Tier A/B/C, Iris Xe) đều **chưa đo** (không dùng số từ llvmpipe). Chưa kiểm chạy live COM WebView2 trên Windows trong đợt này; phần `gpu_switch` chia sẻ trực tiếp thiết bị với `DevelopHost` còn chờ nối riêng.
- **Chạy app thật 2027-01-02** (RTX 5070 Ti, DX12, bản release, DNG tổng hợp 6000×4000, profile tạm, máy đang chạy thêm việc khác): khung được dựng trên GPU. App ghi "GPU: CPU" và báo "Không tìm thấy card đồ họa" vì `GpuSwitchState` chỉ có GPU sau khi người dùng đổi GPU, nên `app_get_info.gpu` luôn là `null`. Nay app dò GPU lúc khởi động bằng cùng hàm chọn adapter với preview (`preview_adapter`); trạng thái ghi "GPU: NVIDIA GeForce RTX 5070 Ti" và banner không còn. Nếu có GPU nhưng không mở được, preview phát `dev://degraded` (`cpu_fallback`) một lần.
  - Log `frame rendered` sau khi sửa: mở thiết bị 2,2 s; khung đầu L3 dựng bằng CPU 49 ms vì GPU chưa mở xong (đúng thiết kế); khung cuối L2 1500×1000 đầu tiên trên GPU 477 ms; kéo Exposure 8 lượt: L4 375×250 3,3–14,4 ms, L3 750×500 9,5–11,8 ms. Đây là thời gian render trong core, chưa gồm chuyển khung sang WebView2; chưa đo p95 hay Tier B/C.
  - Test: `cargo test -p literaw-app --test gpu_switch app_get_info_reports_the_gpu_before_any_switch`; `cargo test -p literaw-app --test open_image_ipc unopened_gpu_reports_cpu_fallback_once`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Image Scientist: ___  PM: ___
