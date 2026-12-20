---
id: VER-F02
spec: SPEC-F02
status: Draft
date: 2026-12-19
---
# Báo cáo kiểm chứng — SPEC-F02 (Spike preview sink)

> Điền trong T-F02-07 từ JSON `spikes/preview-sink/results/` và các mục T-F02-01..05 bên dưới. Ô `…` hoặc "KKL" = chưa đo / không kết luận; không điền ước lượng. Phân tích + ma trận điểm: `report.md`.

## 0. Câu trả lời spike & quyết định
| Câu hỏi | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 SharedBuffer qua Tauri 2, ring tái dùng | **Có** trên WebView2 thô: ring 3 slot tạo + post 1 lần, tái dùng 300 khung, 0 lỗi. Qua `with_webview` của Tauri: **chưa chạy** | AC-F02-04, TC-INT-SPKPRV-003 (T-F02-03, PR #87) |
| SQ2 Mode B đạt G1/G2/G3 | **Không kết luận**: M-B/M-C chưa có (BLK-007), E2E S1 của B chưa đo. Chặng đo trên M-A: readback p95 0.54 ms (AMD iGPU 2.06 ms), copy p95 1.42 ms, publish→release p95 17.99 ms, 180.8 khung/s | §2.4; README §4, §6 |
| SQ3 Biến thể C tốt nhất; C đạt NFR-004? | C2 nhỉnh hơn C1 về E2E (p95 171.5 so với 174.9 ms) nhưng **cả hai không đạt NFR-004** (≈ 5× ngưỡng 33 ms, 15–17 FPS) trên M-A. C3 chưa đo live | §2.2; `results/M-A/*.json` |
| SQ4 Mode A khả thi / overlay | Swapchain trên HWND con: **có**. Overlay DOM vẽ đè lên surface: **không** (airspace: WebView2 nền trong suốt không lộ swapchain anh em bên dưới; surface đặt trên thì che DOM). Chỉ thấy DOM qua **lỗ vùng chữ nhật** (`SetWindowRgn`), không blend alpha. Resize + DPI 150%: **có**. Present (CPU acquire→present, Mailbox) p95 0.27 / 0.18 ms (2 run) | TC-INT-SPKPRV-004, `spikes/preview-sink/results/mode_a/*.png`; M-A, WebView2 thô (chưa qua host Tauri) |
| SQ5 RAM/CPU từng mode | **Không kết luận**: S5/S6 và CPU% chưa đo cho mode nào (`mem` rỗng trong JSON) | §2.3 |
| SQ6 Bit-exact RGBA8 | **Có** cho B (300 khung, từng pixel) và C1 (62 khung, checksum 256×256). C2 lossy (chỉ kiểm `gen`, 0 lỗi/68 khung). C3: chưa đo live | AC-F02-04, §2.2 |
| SQ7 Mode C trên WSLg | **Không kết luận**: WSL thiếu WebKitGTK, harness chưa có host Tauri | AC-F02-09 |
| **Quyết định MVP** | mode chính: **B** (Windows) · fallback + Linux dev: **C3** · C1/C2 loại (trượt G1/G2 trên M-A) · A không vào MVP · luật áp dụng (§2.7): luật 1–4 chưa xác lập đủ Gate → quyết định tạm theo plan §6, luật 4 không kích hoạt; điều kiện đảo ở ADR-012 mục 5 | ADR-012 (đề xuất), `report.md` §3–4 |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F02-01 | REQ-F02-01, 12 | TC-INT-SPKPRV-001 | Một phần: có `report.md`, ma trận điểm, ADR-012 (đề xuất), quyết định MVP + fallback, SQ1–SQ7 có câu trả lời; bảng số đo M-B/M-C **chưa đủ ô** (BLK-007) | `report.md`, `docs/04-architecture/adr/ADR-012-preview-sink.md` |
| AC-F02-02 | REQ-F02-02, 03, 11 | TC-PERF-SPKPRV-001, TC-UNIT-SPKPRV-001 | TC-UNIT-SPKPRV-001: Pass · TC-PERF-SPKPRV-001: M-A C1/C2 đã có JSON (`spikes/preview-sink/results/M-A/*.json`); M-B/M-C chưa đo (BLK-007) | `spikes/preview-sink/ui/tests/stats.test.ts` (8/8 pass trên WSL + Windows); tổng hợp số đo và khoảng trống tại `spikes/preview-sink/results/README.md` |
| AC-F02-03 | REQ-F02-04 | TC-INT-SPKPRV-002 | … | … |
| AC-F02-04 | REQ-F02-05, 06 | TC-INT-SPKPRV-003 | Pass (ring B, chưa đo B') | `spikes/preview-sink/src-tauri/src/sink/shared_buffer.rs` `live::live_ring_300_frames_bit_exact` (Windows, WebView2 runtime 159.0.4402.55, controller WebView2 thô — chưa chạy qua `with_webview` của Tauri): 3 SharedBuffer tạo + post đúng 1 lần (JS thấy 3), 300 khung R2 2560×1440 tái dùng ring, **0 lỗi** (magic/gen header/lùi gen/từng pixel). Release: present copy p50/p95 = 0.93/1.42 ms, publish→release p50/p95 = 15.04/17.99 ms, 180.8 khung/s, busy retry 2136, event JSON ≤ 104 B, tạo ring 0.10 ms. Fallback `SPIKE_FORCE_NO_SHAREDBUFFER=1` và lỗi tạo → C3 + `fallback_reason`: unit test 6/6 pass (WSL + Windows); `ui/tests/sharedBuffer.test.ts` pass |
| AC-F02-05 | REQ-F02-07 | TC-PERF-SPKPRV-002 | C1, C2: đã đo (§2.2, M-A, không qua host Tauri) · C3 live: chưa đo | `spikes/preview-sink/src-tauri/src/sink/protocol.rs` `live::live_s1_r2_c1_c2` (PR #90): `runBenchmark` + adapter thật trong WebView2 159.0.4402.55, khung từ `RenderScheduler` thật; input/sự kiện đi qua web message thay IPC Tauri. 10 run, JSON hợp lệ schema |
| AC-F02-06 | REQ-F02-08 | TC-INT-SPKPRV-004 | Pass (probe trả lời đủ): swapchain hiển thị **có** · overlay DOM trên surface **không** (chỉ qua lỗ `SetWindowRgn`) · resize/DPI 150% **có** · present p95 0.27 ms | `spikes/preview-sink/src-tauri/src/sink/native_surface.rs` `live::live_mode_a_probe` (`--features native-surface`, Windows M-A, RTX 5070 Ti DX12, WebView2 159.0.4402.55, controller thô trong cửa sổ Win32 — harness chưa có host Tauri). Chụp màn hình (BitBlt màn hình sau DWM) 4 cấu hình: A surface dưới WebView2 trong suốt → surface **không** thấy, DOM thấy; B surface trên → surface thấy, DOM bị che; C surface trên + lỗ vùng → cả hai thấy; D resize client 884×661→1184×811 + `set_bounds` + đục lỗ lại → cả hai thấy. DPI 150% giả lập bằng `ICoreWebView2Controller3::SetRasterizationScale(1.5)` (process PMv2, màn hình thật 96 dpi): `devicePixelRatio` = 1.5, div CSS (200,150) nằm đúng ở (300,225) px vật lý trên surface. Present mode mặc định = Mailbox; 300 khung đổi màu, acquire→present CPU p50/p95/p99 = 0.14/0.27/0.59 ms (run 1), 0.09/0.18/0.59 ms (run 2); latency tới màn hình chưa đo |
| AC-F02-07 | REQ-F02-09 | TC-PERF-SPKPRV-003 | … | … |
| AC-F02-08 | REQ-F02-10 | TC-INT-SPKPRV-005 | Pass | `spikes/preview-sink/src-tauri/tests/device_lost_int.rs` (WSL Vulkan llvmpipe + Windows DX12 RTX 5070 Ti: 4/4 pass; luật 1% đúng, 0 crash, recover OK; CLI DX12 R2 RTX 5070 Ti readback p95 = 0.54 ms @ 8 ms load, AMD Radeon iGPU readback p95 = 2.06 ms @ 8 ms load, WSL llvmpipe R1 readback p95 = 5.51 ms @ 2 ms load) |
| AC-F02-09 | REQ-F02-07 | TC-INT-SPKPRV-006 | Chưa chạy | WSL thiếu WebKitGTK và harness chưa có host Tauri |
| AC-F02-10 | REQ-F02-13 | TC-INT-SPKPRV-007 | Pass trên WebView2 thô (DevTools trong app Tauri: chưa kiểm) | `sink/protocol.rs` `csp_only_adds_literaw` + `live`: dưới CSP của `tauri.conf.json`, `fetch("https://example.com/")` bị chặn; host được yêu cầu chỉ gồm `tauri.localhost`, `literaw.localhost`. CSP thêm `literaw:` và dạng WebView2 của nó `http://literaw.localhost` |
| (unit) | — | TC-UNIT-SPKPRV-002, TC-UNIT-SPKPRV-003 | TC-UNIT-SPKPRV-002: Pass · TC-UNIT-SPKPRV-003 (schema): Pass · QOI (T-F02-04): Pass — 3 ảnh, Rust `qoi_fixtures_match_encoder` (WSL + Windows) ↔ JS `ui/tests/qoi.test.ts` (WSL) bit-exact | `spikes/preview-sink/src-tauri/tests/barcode_unit.rs` (6/6 pass trên WSL + Windows); `spikes/preview-sink/ui/tests/schema.test.ts` (3/3 pass trên WSL + Windows: validate `contracts/bench-result.schema.json`) |

## 2. Ngân sách & số đo
### 2.1 Máy đo
| Máy | CPU | RAM | GPU | Driver | Windows build | WebView2 | Refresh | Ghi chú |
|---|---|---|---|---|---|---|---|---|
| M-A | AMD Ryzen 9 9950X3D | 31 861 MB | NVIDIA GeForce RTX 5070 Ti | 32.0.16.2124 | 10.0.26300.10251 | 159.0.4402.55 | 278 Hz (đo rAF) | Không phải 60 Hz như plan §2.4; power plan/app nền không kiểm soát |
| M-B | … | … | … | … | … | … | … | |
| M-C | … | … | … | … | … | … | … | |
| M-W | … | … | … (WSLg) | … | … | WebKitGTK … | … | |

### 2.2 S1 slider drag, R2 2560×1440 (gpu_load … ms)
| Máy | Mode | E2E p50 / p95 / p99 (ms) | FPS median | Readback p95 (ms) | Encode/copy p95 | Upload p95 | Bytes/khung | CPU% tổng | Run hợp lệ |
|---|---|---|---|---|---|---|---|---|---|
| M-B | B | … | … | … | … | … | … | … | …/3 |
| M-B | C1 | … | … | … | … | … | … | … | …/3 |
| M-B | C2 | … | … | … | … | … | … | … | …/3 |
| M-B | C3 | … | … | … | … | … | … | … | …/3 |
| M-C | B | … | … | … | … | … | … | … | …/3 |
| M-C | C1 | … | … | … | … | … | … | … | …/3 |
| M-C | C3 | … | … | … | … | … | … | … | …/3 |
| M-A | B | chưa đo (E2E S1) | 180.8 khung/s (ring, không phải FPS hiển thị) | 0.54 (CLI T-F02-01) | copy 1.42 | … | event ≤ 104 B + slot | chưa đo | 0/3 (ring 300 khung: pass) |
| M-A | C3 | chưa đo live | … | … | … | … | … | … | 0/3 |
| M-A | A | present CPU p95 0.18–0.27 (probe) | … | n/a | n/a | n/a | n/a | chưa đo | probe |
| M-A | C1 | 141.6 / 174.9 / 196.6 | 17 | 1.33 | 13.7 | 1.3 | 5 705 697 | chưa đo | 3/3 |
| M-A | C2 | 136.6 / 171.5 / 184.8 | 15 | 1.19 | 72.4 (không SIMD) | 5.9 | 571 325 | chưa đo | 3/3 |

C1/C2 (T-F02-04, gpu_load 8 ms): median của 3 run, sau 1 run warm-up bỏ đi. **Không chạy qua host Tauri** (harness chưa có), xem AC-F02-05. Decode p95: C1 (JS `decodeQoi`) 27.3 ms, C2 (`createImageBitmap`) 14.7 ms. Khung hiển thị trên 600 input: C1 166–169, C2 137–146. Cả hai **không đạt 33 ms** trên máy này. JPEG build không có NASM (`CMAKE_ASM_NASM_COMPILER=NOTFOUND`) nên số encode C2 bi quan, cần đo lại khi có SIMD.
Validation 300 input: C1 62 khung hiển thị, 0 sai/xé/lùi (checksum vùng 256×256); C2 68 khung, 0 sai/xé/lùi (chỉ kiểm `gen`). Chưa đủ 300 khung hiển thị như AC-F02-03.

### 2.3 Kịch bản khác
| Kịch bản | Máy | Mode | Kết quả chính | Ghi chú |
|---|---|---|---|---|
| S2 ½ res | M-B / M-C | … | E2E p95 … | |
| S3 pan/zoom | … | … | FPS … | NFR-005 tham khảo |
| S4 dirty-rect | … | … | E2E p95 … | tùy chọn |
| S5 idle (RAM) | M-B / M-C | … | baseline … MB, delta … MB | G5 |
| S6 soak 5' | M-B | … | growth …%, crash … | G6 |
| R3 4K | M-A | … | … | stress |

### 2.4 Cổng
| Cổng | Mục tiêu | B | C1 | C2 | C3 | A | Đạt (mode nào) |
|---|---|---|---|---|---|---|---|
| G1 E2E p95 (M-B, R2) | ≤ 33 ms | KKL (M-B chưa có; E2E B chưa đo) | Trượt (M-A 174.9) | Trượt (M-A 171.5) | KKL (chưa đo live) | KKL (latency tới màn hình chưa đo) | không mode nào được xác nhận đạt |
| G2 FPS (M-C, R2) | ≥ 30 | KKL (M-C chưa có) | Trượt (M-A 17) | Trượt (M-A 15) | KKL | KKL | không mode nào được xác nhận đạt |
| G3 readback p95 (M-C, R2) | ≤ 8 ms | KKL (M-C chưa có; M-A 0.54, AMD iGPU 2.06) | KKL (M-A 1.33) | KKL (M-A 1.19) | KKL | n/a | KKL: chỉ có M-A/iGPU AMD, chưa có M-C |
| G4 toàn vẹn pixel | 0 lỗi | Đạt (300 khung) | Đạt (62 khung) | (chỉ gen) Đạt (68 khung) | KKL (chưa đo live) | KKL (không có readback) | B, C1, C2 |
| G5 RAM delta (S5) | ≤ 80 MB | KKL (S5 chưa đo) | KKL | KKL | KKL | KKL | KKL |
| G6 soak | < 5%, 0 crash | KKL (S6 chưa đo) | KKL | KKL | KKL | KKL | KKL |

## 3. Golden/Ảnh
- Ảnh chụp: harness vi pattern (mỗi mode): … · Mode A (T-F02-05, `spikes/preview-sink/results/mode_a/`): `mode_a_below_webview.png` (surface dưới WebView2 trong suốt: chỉ thấy nền cửa sổ + div đỏ), `mode_a_on_top.png` (surface xanh che DOM), `mode_a_hole.png` (surface xanh + div đỏ qua lỗ `SetWindowRgn`), `mode_a_resized.png` (sau resize, DPI 150%; viền đen là nền cửa sổ STATIC thử chưa vẽ lại, không thuộc surface)

## 4. i18n / Tooltip / Guide / A11y
- n/a (harness). Khuyến nghị UX (½ res khi kéo): S2 chưa đo nên không bắt buộc; giữ `level`/`is_final` trong hợp đồng để bật luật 3 nếu B trượt G1 trên M-B (`report.md` §5).

## 5. Hiến chương
- [x] 3.1/3.2 số đo so với NFR-004/005 (C1/C2 trượt NFR-004; B/C3 KKL; NFR-005 chưa đo)  - [x] 4.3 không chuyển màu ngầm (bit-exact B, C1)  - [x] 12.1 không crash khi mất thiết bị  - [x] 13.1 spike trên `main` trong `spikes/` (CHG-014)  - [ ] NFR-044 CSP chặt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q7 → kết luận: Q1 kết quả ghi ADR-012, không sửa ADR-005 · Q2 renderer tổng hợp, IMP-UI-002 coi là xong qua SPEC-F02 (sửa 04_IMPLEMENTATION_PLAN ở PR riêng) · Q3 M-B/M-C không có → G1–G3 KKL; ADR-012 thay mặc định "Mode C" bằng B + C3 vì C1/C2 trượt G1 trên M-A (cần người duyệt chấp nhận) · Q4 giữ tên `05_API_CONTRACTS` · Q5 giữ G5 ≤ 80 MB và luật 1%, chưa có số để xem lại · Q6 `webview2-com`/`windows` vào BOM (B được chọn), `qoi` không vào BOM · Q7 đã chạy trên 159.0.4402.55, chưa xác minh bản tối thiểu/Win10 22H2
- Dependency mới đề xuất vào BOM (webview2-com/windows/qoi): `webview2-com` 0.39.1 — MIT; `windows` 0.62.2 — MIT OR Apache-2.0 (cùng bản tauri/wry đã kéo; `cargo deny check licenses bans` trên crate spike: ok). `qoi` 0.4.1 và `turbojpeg` 1.6.0 (BOM #5; chỉ Windows, `require-simd` tắt): `cargo deny --config deny.toml check licenses bans` trên crate spike: ok
- Việc chuyển giao: SPEC-F04 (event/command), IMP-UI-003 (FrameSource, WebGL), SPEC-P11 (độ phân giải tương tác), IMP-FND-009 (baseline bench): xem `report.md` §5 và `contracts/preview-sink.md` §6
- Ngoại lệ Constitution 13.1: mã harness spike đã vào `main` dưới `spikes/preview-sink/` qua PR #76…#102; PR T-F02-07 chỉ chứa tài liệu.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Frontend: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q3: Đo G1–G3 trên M-B và M-C (Windows thật); nếu thiếu M-C thì G2/G3 'chưa kết luận' và giữ Mode C mặc định.
- [ ] V-Q5: Xác nhận lại ngưỡng G5 (≤ 80 MB) và luật 1% khung lỗi theo số đo Windows (TC-PERF-SPKPRV-003).
- [ ] V-Q7: Xác minh phiên bản WebView2 tối thiểu hỗ trợ SharedBuffer và hành vi trên Windows 10 22H2 (NFR-022); ghi vào ADR của F02 (preview sink).
