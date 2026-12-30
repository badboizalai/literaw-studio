---
id: VER-P11
spec: SPEC-P11
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P11

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P11-01 | REQ-P11-01 | TC-UNIT-PYR-001 | Đạt | PR #130: `cargo test -p literaw-core --test pyramid` 4/4 (llvmpipe; RTX 5070 Ti Vulkan). Sai số GPU ≤ 1e-3 × max(1, giá trị): RGBA16F ulp 1/512 ở [2,4). DX12 chưa chạy |
| AC-P11-02 | REQ-P11-02, -03 | TC-PERF-PYR-001, TC-PERF-PYR-002 | Chưa đạt: mới đo phần mosaic → khung đầu trên mosaic tổng hợp (§2.3); chưa có unpack, đồ thị node, sink, ảnh nhúng, tệp RAW thật | `cargo test --release -p literaw-app --test open_nonblocking open_to_first_frame -- --nocapture` |
| AC-P11-03 | REQ-P11-04 | TC-INT-PYR-001 | Đạt một phần (T-P11-04, T-P11-18): decode giả 2 s, 10 patch mỗi lệnh ≤ 50 ms, khung đầu ở version 10, chuỗi `loading → rendering → idle → refining → idle`; decode lỗi → đúng 1 `dev://open-failed` (không kèm `detail`), không `render-state` sau đó; hủy → không `open-failed`. T-P11-20: `dev_open_image` qua IPC (mock runtime) với DNG tổng hợp 64×48 giải mã bằng LibRaw thật cho L3 rồi L2 `final`; `dev_set_params` cho khung mới đúng `paramsVersion`; tệp hỏng → đúng 1 `dev://open-failed`, ảnh khác vẫn mở được; đóng khi đang nạp thì luồng render kết thúc dù còn lệnh giữ session; đóng ảnh thì cache node của session về 0. **Chưa có:** đo với `lib_list_images` chạy song song, tệp RAW thật từ máy ảnh | `cargo test -p literaw-app --test open_image_ipc` 8/8; `cargo test -p literaw-app --test open_nonblocking` 5/5 (1 ignored: timing); `cargo test -p literaw-core --lib pyramid` |
| AC-P11-04 | REQ-P11-05 | TC-E2E-PYR-001 | Partial: vitest component 5/5 xanh (`ui/tests/develop/crossfade.test.ts`); E2E trình duyệt thật, trace canvas và ΔE00 30 ảnh chưa chạy | |
| AC-P11-05 | REQ-P11-06 | TC-UNIT-PIPE-005, TC-UNIT-PYR-002 | Đạt | T-P11-03: `cargo test -p literaw-core --test level_table` 4/4 (bảng 99 hàng lưới + bảng tay; WSL, llvmpipe không dùng) |
| AC-P11-06 | REQ-P11-07, -08 | TC-PERF-PYR-003, TC-INT-PYR-002 | Đạt phần core với lưới cố định 512², tối đa 2 tile đang xử lý, LRU 64 tile, đọc lại khung GPU xác nhận L1 lấp vùng thiếu và `is_final` khi đủ L0. Smoke 61MP đo ở §2. Còn thiếu đo từ thao tác đến hiển thị trên Tier B. | `cargo test -p literaw-core --test viewport` và `cargo test -p literaw-core --test viewport -- --ignored --nocapture` |
| AC-P11-07 | REQ-P11-09 | TC-INT-PYR-003 | Đạt phần core. 12/40 tile trong viewport được yêu cầu render trước, 28 tile cũ chờ pan vào viewport. Bỏ kết quả trả về từ version cũ và chuyển node bẩn N08 cho tile từ revision liền trước. | `cargo test -p literaw-core --test viewport refreshes_only_twelve_visible_tiles_and_discards_late_results` |
| AC-P11-08 | REQ-P11-10 | TC-UNIT-PYR-003, TC-INT-PYR-004 | Đạt một phần | T-P11-06: `cargo test -p literaw-core --test memory_budget` 7/7 + `--lib memory` 2/2 trên WSL và Windows (RTX 5070 Ti: DXGI đọc được VRAM). Allocator report ±5 % mới đo trên 4 buffer thử; cấp phát thật của pipeline chưa đi qua ledger |
| AC-P11-09 | REQ-P11-11 | TC-INT-PIPE-015, TC-INT-PYR-005 | Đạt một phần (T-P11-07, T-P11-10): thang + phục hồi 70 %/10 s + event một lần (core), app ánh xạ sang `DevDegraded`; bậc 3 thu tile 100 % từ 512²→256² và giảm sức chứa cache (64→32, không ít hơn số tile đang thấy; tắt prefetch), phục hồi khi ngân sách trở lại. **Chưa làm:** nối vào EditSession và export dưới áp lực VRAM thật | `cargo test -p literaw-core --test degrade --test viewport_degrade`; `cargo test -p literaw-app --test low_vram` |
| AC-P11-10 | REQ-P11-12 | TC-INT-PYR-006 | Đạt một phần (T-P11-08): LRU, autosave trước khi giải phóng (ghi lỗi → giữ lại), giữ params + L4, xoá cache GPU của session. **Chưa có:** đo VRAM thật ≥ 90 %, thời gian quay lại L2; chưa nối vào app (`SessionBuffers` chưa có bản thật) | `cargo test -p literaw-app --test residency` 3/3 |
| AC-P11-11 | REQ-P11-13 | TC-PERF-PYR-004, TC-UNIT-PYR-004 | Chưa chạy | |
| AC-P11-12 | REQ-P11-14 | TC-UNIT-PIPE-004, TC-UNIT-PYR-005 | Đạt | `tile_plan_prop` 6/6 trên WSL. Proptest 1.000 cấu hình kiểm phủ kín, không chồng lấn, thứ tự dải và halo bội 16. Ca cố định gồm 102MP, 61MP, 24MP và 6001×3999. Kiểm thêm 200 cấu hình ánh xạ ngược N17, halo nguồn khi thu nhỏ và vùng nguồn của thao tác heal. |
| AC-P11-13 | REQ-P11-15, -17 | TC-INT-PIPE-009, TC-GOLD-PYR-001 | Đạt phần lấy mẫu L3 của TC-GOLD-PYR-001(b) trên dữ liệu tổng hợp. TC-INT-PIPE-009 (T-P11-13): xuất tile 256/512/1024 qua N01, RCD, N17, N18 khớp toàn khung 0 LSB 16-bit trên mosaic tổng hợp 1500×1301; so với CPU ΔE00 max 0,0035. T-P11-19 (CHG-0085): `DevelopExecutor` + `DevelopTileSource` nối chuỗi CPU N04N..N16 → `TileExporter` (N17/N18) trên ảnh tổng hợp 256×192: tile 128 vs toàn khung đạt ΔE00 max ≤ 0,1 (cục bộ: exposure, curve, sharpen, HSL, crop/rotate) và ΔE00 p99 ≤ 0,3 (có N08 bilateral dùng chung lưới toàn ảnh), khớp CPU toàn khung ΔE00 p99 ≤ 0,3. Kiểm chứng bộ G-PYR thật, N10 theo tile và các node chưa nối (§6.1) còn mở; preview trong `literaw-app` gọi từ T-P11-20, export chờ T-P12-11. T-P11-16: G-PYR tổng hợp, 4 ảnh ≥ 800 px, tile 512 vs 1024 lệch 0 LSB 16-bit. | `cargo test -p literaw-core --test tile_export tiles_match -- --nocapture` 2/2; `cargo test -p literaw-core --test global_passes -- --nocapture` 3/3; `cargo test -p literaw-core --test develop_chain -- --nocapture` 7/7 (WSL, llvmpipe).; `cargo test -p literaw-testkit --test pyramid_golden` |
| AC-P11-14 | REQ-P11-16 | TC-INT-PYR-007, TC-PERF-PYR-005 | Đạt phần thứ tự và bộ nhớ (T-P11-13): 102MP tổng hợp 16-bit, 108 tile, mỗi hàng đúng 1 lần, VRAM đỉnh 238 MB, RAM thêm 160 MB (N01, RCD, N17, N18, halo 128). **Chưa có:** mức dùng GPU ≥ 70 % trên dGPU, đồ thị node đầy đủ | `cargo test -p literaw-core --test tile_export -- --nocapture` 7/7 (WSL, llvmpipe) |
| AC-P11-15 | REQ-P11-18 | TC-GOLD-PYR-002, TC-INT-PIPE-010 | **Chưa đạt** (T-P11-16). G-PYR tổng hợp 12 ảnh (chưa có 12 RAW thật): 11 ảnh đạt ΔE00 p95 ≤ 0,64, SSIM ≥ 0,990; L2 vs L0 ΔE00 mean ≤ 0,29 (đo cả 12). Lỗi thật: `pyr-06` preset có dehaze + tone đạt p95 8,49, SSIM 0,9788; bỏ dehaze còn p95 0,51. Ca này ghi `known_failure` trong `g-pyr.json`, ngưỡng giữ nguyên trong test `known_preview_export_mismatches` (`#[ignore]`, đang đỏ). Cần task sửa N10 trong `DevelopExecutor`. | `cargo test -p literaw-core --test develop_chain preview_l2_matches_downscaled_export_within_threshold -- --nocapture` (WSL, llvmpipe); `cargo test -p literaw-testkit --test pyramid_golden` |
| AC-P11-16 | REQ-P11-19 | TC-PERF-PYR-005 | Chưa đạt: mới có bench trên mosaic tổng hợp với N01, RCD, N17, N18 (§2). Chưa đo dGPU, Iris Xe, ảnh thật, preset "Cưới sáng" | `cargo bench -p literaw-core --bench export_render` |
| AC-P11-17 | REQ-P11-20 | TC-INT-PYR-008 | Đạt trên llvmpipe (T-P11-13): 61MP, hủy ở tile 20/70, dừng sau 12 ms, `abort` đúng 1 lần, VRAM về mức trước export. Lỗi trả về là `PyrError::Cancelled`; ánh xạ `E_CANCELLED` ở job P12. Encoder thật chưa đo: hủy phải chờ `push_band` đang chạy | `cargo test -p literaw-core --test tile_export -- --nocapture` |
| AC-P11-18 | REQ-P11-21 | TC-INT-PIPE-014, TC-INT-PYR-009 | Đạt với lỗi giả lập. Preview dựng lại L2 từ mosaic RAM, giữ generation và params, phát một sự kiện `gpu_lost`. Khi mất GPU sau dải đầu, `TileExporter` gọi `abort` để xóa tệp tạm nếu được gọi trực tiếp. Qua lớp khôi phục, sink nhận `restart` và ảnh được render lại từ tile đầu trên device mới. PNG khớp từng byte với lần xuất liền mạch. Mất GPU lần nữa hoặc hủy sẽ xóa tệp tạm. Sink chậm vẫn nhận đủ 1.024 hàng. Kiểm thử luồng ứng dụng thật chờ T-P11-15 và T-P12-11. | PR #569, WSL Vulkan llvmpipe. `cargo test -p literaw-app -p gen-contracts --locked -- --test-threads=1` (device_lost 3/3) và `cargo test -p literaw-core --locked` (tile_export 8/8). |
| AC-P11-19 | REQ-P11-22 | TC-INT-PIPE-012, TC-GOLD-PYR-003 | **Chưa đạt** (T-P11-13, T-P11-16). 10 ảnh G-PYR tổng hợp: 2 lần cùng adapter giống từng byte 8-bit (llvmpipe; AMD iGPU Windows). AMD iGPU vs RTX 5070 Ti (Vulkan): max 1 LSB cả 10 ảnh. AMD iGPU vs WARP (DX12): **2 LSB** ở `pyr-05`, `pyr-08`, `pyr-11` (cả ba preset `local`), nên TC-GOLD-PYR-003 đỏ trên máy có WARP. CI Linux chỉ có một adapter nên không so chéo. Chưa có ảnh thật. | `cargo test -p literaw-core --test tile_export two_runs`; `cargo test -p literaw-testkit --test pyramid_golden` (WSL); Windows: `win-run T-P11-16 cargo --config "env.LIBRAW_NO_EXTERNAL='1'" test -p literaw-testkit --test pyramid_golden -- --nocapture` |
| AC-P11-20 | REQ-P11-23 | TC-INT-PYR-010 | Đạt với sink mock và với `ChannelRaw` (T-P11-20): header `LRPF` 32 byte, `gen` tăng dần, mỗi lần một khung trên đường tới UI, khung cũ đang chờ bị khung mới thay. **Chưa có:** `SharedBuffer` (T-P11-21), WebView2 thật, UI nhận khung (T-U04-13) | `cargo test -p literaw-app --test frames_order` 5/5; `cargo test -p literaw-app --test open_image_ipc` 9/9 |
| AC-P11-21 | REQ-P11-24 | TC-INT-PYR-011 | Một phần: kích thước `edge`, RGBA8 sRGB, nhường ở biên pass; chưa đo p95 slider ≤ 10 % (chưa có render GPU) | `cargo test -p literaw-app --test thumb_priority` |
| AC-P11-22 | REQ-P11-25, -26 | TC-PERF-PYR-006 | Chưa chạy (T-P11-08 chỉ kiểm logic trim sau 60 s không session bằng đồng hồ giả; chưa đo soak, working set) T-P11-16 thêm bài soak 500 vòng ở tầng pipeline (`tools/bench/p11_soak`), **chưa chạy**; luồng mở/đóng của app chưa nối. | `cargo test -p literaw-app --test residency`; `bash tools/bench/p11_soak/run.sh` |
| AC-P11-23 | REQ-P11-27 | TC-PERF-PYR-007 | **Chưa đạt** (T-P11-16): chỉ có điều kiện RAM/ngân sách và một ô prefetch sau feature `preview-prefetch`; **chưa có code sản phẩm gọi**, chưa đo 300 ms p95 (chờ T-P11-20). | `cargo test -p literaw-app --lib prefetch` |
| AC-P11-24 | REQ-P11-28 | TC-UNIT-UI-003, TC-INT-PYR-012 | Một phần: TC-INT-PYR-012 đạt (`dev_memory_stats` không đường dẫn); TC-UNIT-UI-003 chưa chạy, chưa quét log của TC-PERF-PYR-006 | `cargo test -p literaw-app --test frames_order` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PYR-001…005, TC-INT-PYR-001…012, TC-GOLD-PYR-001…003, TC-PERF-PYR-001…007, TC-E2E-PYR-001.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-P11-01: phân rã mở 24MP (unpack/upload/binning/L3/L2/sink) | (tham khảo) | 24MP unpack + GPU: 293 ms (dGPU) / 317 ms (iGPU AMD), chưa gồm sink/IPC (§2.1) | M-A, không phải Tier B / Iris Xe | tham khảo |
| Ảnh nhúng hiển thị p95 | ≤ 300 ms | | Tier B | |
| Mở RAW → khung đầu 24MP / 61MP p95 | < 1,5 s / < 2,5 s | | Tier B, SSD | |
| RAF X-Trans 40MP nén (X-T5) | ≤ 3,0 s p95 (Q-P11-01) | | Tier B | |
| Zoom 1:1 tile đầu / pan | ≤ 200 ms / ≥ 55 FPS | 29,5 ms p95 / 316,7 FPS p5 (30 lần tile đầu, 1.660 khung pan trong 5 s, Bayer 61MP tổng hợp, HQ + ghép GPU) | WSL Vulkan llvmpipe | Đã đo đến lúc GPU hoàn tất. Chờ đo trong app Tier B. |
| Slider Low trên iGPU p95 | ≤ 33 ms | chưa đo (spike chỉ có kernel giả trên iGPU AMD, §2.1) | Iris Xe | |
| VRAM preview 24MP / 61MP | ≤ 1,5 GB / ≤ 3 GB | | Tier B | |
| RAM edit 24MP / 61MP / 102MP | ≤ 800 MB / ≤ 1,5 GB / ≤ 1,8 GB | | Tier B | |
| Export render 24MP / 61MP | ≤ 0,9 / 2,3 s dGPU; ≤ 2,5 / 6,5 s Iris Xe; ≤ 9 / 24 s CPU | 2,97 / 6,42 s (trung vị 5 lần; mới có N01, RCD, N17, N18) | WSL Vulkan llvmpipe | Chờ đo dGPU, Iris Xe |
| Export VRAM đỉnh (102MP) | ≤ 0,45 GB | 0,238 GB (tổng hợp; N01, RCD, N17, N18) | WSL Vulkan llvmpipe | Đạt; chờ đo Tier B |
| Hủy export | ≤ 200 ms | 12 ms (sink giả) | WSL Vulkan llvmpipe | Đạt; chờ đo với encoder thật |
| Device lost phục hồi | < 3 s | 51,55 µs (mosaic 32×24, giả lập tạo lại device) | WSL | Chờ đo NFR-033 với preview thật và reset trình điều khiển Windows |
| Soak 500 mở/đóng | RAM +< 5 %, VRAM ±32 MB | | Tier B | |
| RAM idle sau 60 s không session | < 400 MB | | Tier B | |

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
- X-Trans binning 1/3 rồi box 2× cho L2 = **1/6** (X-T5: 1312×866), không phải 1/4 như Bayer: nhỏ hơn viewport 2560 px. T-P11-02/03 cần tính đến (dùng L1 cho X-Trans); chưa sửa spec.

### 2.2 Ghi chú Q-P11-01 (RAF X-Trans nén ≥ 40MP)
| X-T5 unpack | trung vị | p95 |
|---|---|---|
| OpenMP tắt (hiện tại) | 1282 | 1291 |
| OpenMP bật, không giới hạn luồng | 167 | 169 |
| OpenMP bật, `OMP_NUM_THREADS=4` (n=10) | 499 | 503 |

- Đề xuất: **giữ ngưỡng ≤ 3,0 s p95** đã chốt ở CHG-0020; **bật OpenMP cho LibRaw** qua task riêng (lợi 87 % trên M-A, 61 % với 4 luồng; vượt mức ≥ 20 % của V-Q5 trong F01). Điều kiện: qua license/DLL gate và installer đóng gói `vcomp140.dll`; kiểm tra tương tác với pool rayon và `performance.threads`.
- Sau khi đo lại trên máy Tier B mới xét hạ ngưỡng X-T5 về 1,5 s. `OMP_NUM_THREADS=4` trên 9950X3D không mô phỏng được CPU Tier B.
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

## 3. Golden/Ảnh
| Bộ | Tiêu chí | Kết quả |
|---|---|---|
| Tile vs full — chỉ node cục bộ | ΔE00 max ≤ 0,1 | |
| Tile vs full — có node global | ΔE00 p99 ≤ 0,3; không đường nối | |
| Tile 512² vs 1024² | ±1 LSB 16-bit | |
| Preview L2 vs export (G-PYR 12 ảnh) | ΔE00 p95 ≤ 1,0; SSIM ≥ 0,98 | |
| L2 vs L0 thu nhỏ | ΔE00 mean ≤ 1,0 | |
| Cùng adapter / khác adapter | bit-identical / ±1 LSB 8-bit | |

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `view.zoom.*`, `view.status.*`, `common.settings.performance.*`  - [ ] tooltip 4 trường  - [ ] `aria-live` trạng thái tải  - [ ] `prefers-reduced-motion`

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 2, 3.1, 3.4, 4, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P11-01…09 đã chốt ở CHG-0020 (spec §9). Theo dõi: CHG cộng thêm `'loading'` vào `SPEC-F04` trước T-P11-04 (Q-P11-03); đồng bộ NFR-001/FR-006/`02_IMAGE_PIPELINE` §3 ở đợt sync tài liệu.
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
| `N02` LensVignetting | **Chưa nối** | Bỏ qua khi không có `VignetteModel` trong `GeomMap::lens` hoặc `lens.enable == false` / `lens.vignette == 0`; ghi `tracing::warn!` một lần (`node="N02"`) khi có vignette đang bật | `apply_vignette_cfa` chạy trên CFA trước demosaic, chưa nối vào `build_from_mosaic` và `DemosaicNode` |
| `N04` DemosaicHighlight | Preview nhận pyramid đã demosaic; `ExportSource::Raw` chạy `DemosaicNode` trước chuỗi chung | `build_from_mosaic` dùng half-size nên bỏ qua giai đoạn H (`hl_reconstruct`); nguồn tuyến tính giữ kết quả demosaic đã nhận | Mở ảnh dùng half-size (T-P11-20). Còn job xuất (T-P12-11) và demosaic đầy đủ cho L0 |
| `N04N` Denoise | Nối một phần (`DenoiseNode` classic khi có `NoiseModel`) | Khi `noise_model == None` và `luma > 0 \|\| chroma > 0`: ghi `tracing::warn!` một lần (`node="N04N"`) và bỏ qua. Khi `mode == ai`: ghi `tracing::warn!` một lần và lùi về classic | Ước lượng/nạp `NoiseModel` trong luồng mở ảnh và backend AI denoise |
| `N04R` HealCloneRemove | **Chưa nối** | Bỏ qua khi `heal.ops` rỗng; ghi `tracing::warn!` một lần (`node="N04R"`) khi khác rỗng | Chưa có bộ thực thi CPU cho các thao tác heal/clone/remove (SPEC-M06) |
| `N05` WhiteBalance | Nối cho `SourceColor::Raw` (as_shot/custom/picker); một phần cho `Auto` và `WorkingRgb` | `SourceColor::Raw` + `wb.mode == auto`: ghi `tracing::warn!` một lần và dùng as-shot. `SourceColor::WorkingRgb` + `wb.mode != as_shot`: ghi `tracing::warn!` một lần và chỉ bỏ kênh alpha | Nối thống kê Auto WB vào `ColorBaseSource` và WB tương đối cho nguồn RGB |
| `N06` CameraToWorking | Nối ma trận camera + nén gamut cho `SourceColor::Raw` | Khi `profile.id` khác `vn_neutral`/`camera_matrix` hoặc `profile.intensity != 100`: ghi `tracing::warn!` một lần (`node="N06"`) và vẫn dùng ma trận camera | Áp DCP / `LrProfile` trong `ColorBaseSource::resolve` |
| `N10` Presence | Nối cho khung đầy đủ (preview mọi mức, export 1 tile); **chưa nối cho tile con** | Trên tile con (`roi != full_size`) khi `texture`/`clarity`/`dehaze` ≠ 0: ghi `tracing::warn!` một lần (`node="N10"`) và bỏ qua | `PresenceNode::run_cpu` chỉ nhận khung đầy đủ; cần biến thể theo tile dùng lưới L3 chung cho export nhiều tile |
| `N13` LookLut | Nối `LookResolved` (`apply` & `apply_with_color_stack`) khi truyền `lut_loader` | Khi yêu cầu `film_sim`/`lut_id` với `amount != 0` mà không có `lut_loader` hoặc thiếu LUT: ghi `tracing::warn!` một lần (`node="N13"`) và bỏ qua LUT thiếu | Nối thư viện LUT (`LutLibrary`) và mask da AI (`A04`, hiện `mask_ai = None`) |
| `A01` AnalysisImage, `A02` FaceAnalysis, `A03` PersonParsing, `A04` MaskRefine, `A05` SceneSegmentation | **Chưa nối** vào luồng Develop | Bỏ qua bởi bộ thực thi chuỗi pixel (REQ-P02-31) | Nối luồng phân tích nền cung cấp mask A04 cho N13/N14/N15 |
| `N14` LocalAdjustments | **Chưa nối** | Bỏ qua khi `masks` rỗng; ghi `tracing::warn!` một lần (`node="N14"`) khi khác rỗng | Chưa có bộ tổng hợp/raster mask đầu-cuối (brush/analytic/range/AI + L3 haze/noise) cấp cho `LocalNode::prepare` |
| `N15` RetouchLayers | **Chưa nối** | Bỏ qua khi `retouch.layers` rỗng; ghi `tracing::warn!` một lần (`node="N15"`) khi khác rỗng | Chưa có bộ thực thi lớp retouch hợp nhất đọc `retouch.layers` từ `literaw-retouch` |
| `N16` Effects | **Chưa nối** | Bỏ qua khi `grain`/`vignette`/`glow`/`halation` đều có `amount == 0`; ghi `tracing::warn!` một lần (`node="N16"`) khi khác 0 | Chưa có hiện thực CPU/GPU cho hiệu ứng grain, vignette, glow, halation |
| `N19` ExportSharpenResize, `N20` Encode | `export_only: true` (không chạy trong preview) | N/A | N19 gắn qua `ExportRender::post` (`OutputSharpenTilePost`), N20 qua `RowSink` (`literaw-io` / T-P12-11) |

### 6.2 Mở ảnh trong app (T-P11-20, CHG-0085)
`dev_open_image`, `dev_close_image`, `dev_set_viewport` đã đăng ký và chạy đường CPU + `ChannelRaw`. Chưa có mã UI nào gọi ba lệnh này; canvas nối ở T-U04-13, nên người dùng chưa thấy ảnh.

- UI phải gọi `dev_frame_consumed` `{sessionId, generation}` (`generation` = `gen` của khung) cho mọi khung nhận được, kể cả khung bỏ qua. Thiếu lệnh này thì khung sau không được gửi. Dùng lệnh thay cho sự kiện vì Tauri có thể làm mất sự kiện khi hai luồng cùng phát; `frames_keep_coming_while_other_threads_emit_events` tái hiện lỗi này.
- Mỗi khung là toàn ảnh ở một mức L1…L4, tối đa 32 MB; ảnh quá lớn lùi về mức thô hơn. `x, y, w, h` của `dev_set_viewport` mới được kiểm tra hợp lệ; zoom 100 % hiện L1 phóng to cho tới khi có tile L0 (REQ-P11-07).
- Mở lại ảnh đang mở sẽ đóng phiên cũ trước, để hai phiên không ghi đè sidecar của nhau.
- `SampleFrames`, `WbFrames`, `AutoToneFrames` được nạp ở mỗi khung settled. Auto WB (`WbFrame.auto`) và khung mặt cho Auto Tone chưa có. Mặt nạ clip luôn bằng 0 vì pyramid half-size chưa có bitmask của N04.
- Phản hồi `dev_open_image` không tách `masks` và `retouch` như `05_API_CONTRACTS` ghi; hai phần này nằm trong `params`, giống `dev_get_params`.
- Chưa nối: ảnh JPEG/TIFF (báo `dev://open-failed`), `NoiseModel`, `lut_loader`, giới hạn số phiên (`residency`), ledger bộ nhớ cho pyramid.
- Chưa đo: thời gian mở và kéo thanh trượt trên RAW thật, WebView2 trên Windows.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Image Scientist: ___  PM: ___
