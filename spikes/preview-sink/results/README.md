# Kết quả benchmark — SPEC-F02 (T-F02-06)

Tài liệu này tổng hợp **duy nhất các số liệu đã đo và commit** từ T-F02-01..05 (`verification.md`, PR #76, #78, #87, #90, #92). Không có số liệu ước lượng hay bịa đặt; mọi ô chưa đo được đánh dấu rõ ràng để T-F02-07 áp luật quyết định (plan §2.7 & Q3).

## 1. Cấu hình máy đo
| Máy | CPU | RAM | GPU | Driver | Windows build | WebView2 | Refresh | Trạng thái |
|---|---|---|---|---|---|---|---|---|
| M-A | AMD Ryzen 9 9950X3D | 31 861 MB | NVIDIA GeForce RTX 5070 Ti | 32.0.16.2124 | 10.0.26300.10251 | 159.0.4402.55 | 278 Hz (rAF) | Đã đo một phần (WebView2 thô, không qua host Tauri; không phải 60 Hz; power plan/app nền không kiểm soát) |
| M-B | — | — | — | — | — | — | — | Chưa đo (BLK-007: thiếu máy Tier B) |
| M-C | — | — | — | — | — | — | — | Chưa đo (BLK-007: thiếu máy i5 gen10 + UHD 630) |
| M-W | — | — | — | — | — | — | — | Chưa đo (WSL thiếu WebKitGTK; harness chưa có host Tauri) |

## 2. Độ phủ ma trận tối thiểu (plan §2.3)
Ma trận tối thiểu: `B, C1, C3 × S1, S5 × R2 (2560×1440) × M-B, M-C` (3 run hợp lệ/ô).

| Ô ma trận | M-B | M-C | M-A (mở rộng) | M-W (tham khảo) |
|---|---|---|---|---|
| B × S1 × R2 | chưa đo (BLK-007) | chưa đo (BLK-007) | chưa đo E2E S1 (đã đo ring 300 khung, xem §4) | n/a |
| C1 × S1 × R2 | chưa đo (BLK-007) | chưa đo (BLK-007) | **3/3 run hợp lệ** (`M-A/c1-s1-r2-median.json`) | chưa đo |
| C2 × S1 × R2 | chưa đo (BLK-007) | chưa đo (BLK-007) | **3/3 run hợp lệ** (`M-A/c2-s1-r2-median.json`) | n/a |
| C3 × S1 × R2 | chưa đo (BLK-007) | chưa đo (BLK-007) | chưa đo live (mới kiểm luồng tổng hợp JS ở T-F02-02) | chưa đo |
| B / C1 / C3 × S5 (idle RAM) | chưa đo (BLK-007) | chưa đo (BLK-007) | chưa đo | chưa đo |
| S2 / S3 / S4 / S6 / R3 | chưa đo | chưa đo | chưa đo | chưa đo |
| Mode A probe | n/a | n/a | **đã probe** (`mode_a/*.png`, xem §5) | n/a |

## 3. Bảng kết quả S1 (R2 2560×1440, gpu_load 8 ms, M-A) — từ T-F02-04
> Nguồn: `spikes/preview-sink/src-tauri/src/sink/protocol.rs` `live::live_s1_r2_c1_c2` (PR #90), median của 3 run sau 1 warm-up, WebView2 thô 159.0.4402.55 (chưa qua host Tauri).

| Mode | JSON | E2E p50 / p95 / p99 (ms) | FPS median | Readback p95 (ms) | Encode p95 (ms) | Decode p95 (ms) | Upload p95 (ms) | Bytes/khung | Khung hiện / 600 input | Validation (300 input) |
|---|---|---|---|---|---|---|---|---|---|---|
| C1 (QOI) | [`M-A/c1-s1-r2-median.json`](M-A/c1-s1-r2-median.json) | 141.6 / 174.9 / 196.6 | 17 | 1.33 | 13.7 | 27.3 (JS `decodeQoi`) | 1.3 | 5 705 697 | 166–169 | 62 khung, 0 sai/xé/lùi (checksum 256×256) |
| C2 (JPEG q92) | [`M-A/c2-s1-r2-median.json`](M-A/c2-s1-r2-median.json) | 136.6 / 171.5 / 184.8 | 15 | 1.19 | 72.4 (không SIMD) | 14.7 (`createImageBitmap`) | 5.9 | 571 325 | 137–146 | 68 khung, 0 sai/xé/lùi (chỉ kiểm `gen`) |

Ghi chú:
- Cả C1 và C2 đều vượt ngưỡng G1 (33 ms) trên M-A.
- JPEG build không có NASM (`CMAKE_ASM_NASM_COMPILER=NOTFOUND`) nên số encode C2 bi quan, cần đo lại khi có SIMD.
- CPU% tổng và RAM (S5/S6) chưa đo.

## 4. Kết quả Mode B (SharedBuffer ring 3 slot, R2, M-A) — từ T-F02-03
> Nguồn: `spikes/preview-sink/src-tauri/src/sink/shared_buffer.rs` `live::live_ring_300_frames_bit_exact` (PR #87), controller WebView2 thô 159.0.4402.55 (chưa qua `with_webview` của Tauri).

- Ring 3 SharedBuffer tạo + post đúng 1 lần (JS thấy 3), thời gian tạo ring: `0.10 ms`.
- 300 khung R2 2560×1440 tái dùng ring: **0 lỗi** (magic/gen header/lùi gen/từng pixel).
- Release: present copy p50/p95 = `0.93 / 1.42 ms`, publish→release p50/p95 = `15.04 / 17.99 ms`, throughput `180.8 khung/s`, busy retry `2136`, event JSON `≤ 104 B`.
- Fallback `SPIKE_FORCE_NO_SHAREDBUFFER=1` → C3 + `fallback_reason`: unit test 6/6 pass.
- Biến thể B' và benchmark E2E S1 đầy đủ: chưa đo.

## 5. Kết quả Mode A probe (M-A) — từ T-F02-05
> Nguồn: `spikes/preview-sink/src-tauri/src/sink/native_surface.rs` `live::live_mode_a_probe` (PR #92), RTX 5070 Ti DX12, WebView2 159.0.4402.55.

- Swapchain trên HWND con: **có**.
- Overlay DOM vẽ đè lên surface: **không** (airspace; chỉ thấy DOM qua lỗ vùng chữ nhật `SetWindowRgn`, không blend alpha).
- Resize + DPI 150% (giả lập `SetRasterizationScale(1.5)`): **có**.
- Present (Mailbox, 300 khung, CPU acquire→present): p50/p95/p99 = `0.14 / 0.27 / 0.59 ms` (run 1), `0.09 / 0.18 / 0.59 ms` (run 2); latency tới màn hình chưa đo.
- Ảnh chụp: `mode_a/mode_a_below_webview.png`, `mode_a/mode_a_on_top.png`, `mode_a/mode_a_hole.png`, `mode_a/mode_a_resized.png`.

## 6. Số đo readback CLI — từ T-F02-01
> Nguồn: `spikes/preview-sink/src-tauri/tests/device_lost_int.rs` và CLI harness (PR #76).

| Thiết bị / Backend | Độ phân giải | GPU load | Readback p95 |
|---|---|---|---|
| RTX 5070 Ti (Windows DX12) | R2 (2560×1440) | 8 ms | 0.54 ms |
| AMD Radeon iGPU (Windows DX12) | R2 (2560×1440) | 8 ms | 2.06 ms |
| WSL llvmpipe (Vulkan) | R1 (1920×1080) | 2 ms | 5.51 ms |

## 7. Khoảng trống & chặn cần lưu ý cho T-F02-07
1. **BLK-007:** chưa có máy M-B và M-C → G1/G2/G3 trên M-B/M-C chưa kết luận (áp Q3 trong `spec.md`).
2. **Host Tauri:** harness chưa nối command Tauri live cho C3/B/C1/C2 nên các số đo M-A hiện tại chạy qua WebView2 thô.
3. **Thiếu kịch bản:** S5 (RAM delta G5), S6 (soak 5' G6), CPU%, S2 (½ res), và WSLg (M-W, thiếu WebKitGTK).
