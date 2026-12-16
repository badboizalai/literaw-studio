---
id: PLAN-F02
spec: SPEC-F02
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F02 (Spike preview sink)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Không mạng; CSP chặt (REQ-F02-13) |
| 3 Hiệu năng | ✔ | Spike chính là đo NFR-004/005; kết quả thành baseline cho bench CI (IMP-FND-009) |
| 3.4 UI không treo | ✔ | Render/readback trên thread riêng; JS chỉ upload/draw |
| 4 Màu | ✔ (phạm vi hẹp) | Kiểm bit-exact RGBA8 sRGB; quản lý màu hiển thị để P04/U04 |
| 8 License | ⚠ | `webview2-com`, `windows`, `qoi` ngoài BOM → license gate (spec Q6) |
| 9 Clean-room | ✔ | Không xem mã RapidRAW (AGPL) về preview; chỉ tài liệu Microsoft WebView2/Tauri/wgpu |
| 12 Ổn định | ✔ | Mất thiết bị/readback lỗi không crash (REQ-F02-10) |
| 13 Quy trình | ✔ | Spike, time-box, nhánh `spike/` |

## 2. Thiết kế
### 2.1 Kiến trúc harness
```mermaid
flowchart LR
  subgraph WebView2 / WebKitGTK
    IN[Input driver 60 Hz<br/>gen++] -->|invoke set_param gen| CMD
    FS[FrameSource adapter<br/>B / C1 / C2 / C3] --> GL[WebGL2 canvas<br/>texSubImage2D + draw]
    GL --> RAF[rAF → t_present]
    GL -. validation .-> RP[readPixels → decode gen]
  end
  subgraph Rust (Tauri v2 host)
    CMD[command set_param] --> RS[Render scheduler<br/>coalesce: render latest gen]
    RS --> RT[render thread: wgpu<br/>pattern + GPU load + gen barcode]
    RT --> RB[readback ring 3 slot<br/>map_async]
    RB --> SINK{PreviewSink}
    SINK -->|B| SB[SharedBuffer slot k<br/>+ event slot/gen]
    SINK -->|C1/C2| PR[encode QOI/JPEG → literaw://frame/gen]
    SINK -->|C3| CH[Channel RGBA8 raw]
    SINK -->|A| SC[child HWND swapchain present]
  end
  SB & PR & CH --> FS
```
- **Coalescing:** scheduler chỉ render `gen` mới nhất khi đang bận (giống RenderScheduler thật, 01_ARCH §6.2) → đo được độ trễ thực tế khi input nhanh hơn render.
- **Nội dung khung:** gradient + lưới (phát hiện xé/scale) + "barcode" 64×8 px góc trái mã hóa `gen` (u32) bằng ô đen/trắng 8×8 px — đọc được sau scale 1:1. Canvas hiển thị 1:1 pixel thiết bị (`devicePixelRatio`).
- **Tải GPU giả lập:** compute pass lặp trên buffer `rgba16float` kích thước tương ứng 24 MP/61 MP hoặc theo mục tiêu thời gian `gpu_load_ms` (hiệu chỉnh mỗi máy ở đầu run) — mô phỏng chi phí pipeline (dự kiến ≤ 10–15 ms Tier B theo IMP-GPU-005/008).

### 2.2 Hiện thực từng mode (tối thiểu cho spike)
| Mode | Phía Rust | Phía JS | Điểm cần kiểm |
|---|---|---|---|
| **B** SharedBuffer | `WebviewWindow::with_webview` → controller → `ICoreWebView2` cast `ICoreWebView2_17`; environment `ICoreWebView2Environment12::CreateSharedBuffer(size)` ×3; `PostSharedBufferToScript(buf, ReadWrite/ReadOnly, json{slot})` **một lần** mỗi slot; mỗi khung: ghi slot k, emit event `{slot,gen,w,h}` | `chrome.webview.addEventListener('sharedbufferreceived', e => slots[k] = e.getBuffer())`; mỗi khung `texSubImage2D(..., new Uint8Array(slots[k]))`; báo "slot k free" qua invoke nhẹ | Bộ nhớ chia sẻ có thấy cập nhật không cần post lại? Đồng bộ slot (không ghi slot đang upload). Phiên bản runtime tối thiểu (Q7) |
| **C1** QOI | encode QOI (crate `qoi`) → map `gen → bytes`; custom protocol `literaw://frame/{gen}` `Cache-Control: no-store` | `fetch` → `arrayBuffer` → decode QOI (JS, ~100 dòng tự viết) → `texSubImage2D` | encode/decode ms; băng thông |
| **C2** JPEG q92 | encode JPEG (`turbojpeg`, BOM #5) | `createImageBitmap(blob)` → `texImage2D(bitmap)` | artifact (không bit-exact → G4 chỉ kiểm `gen`, không kiểm pixel; ghi rõ) |
| **C3** Channel raw | `tauri::ipc::Channel<InvokeResponseBody::Raw>` gửi header + RGBA8 | `onmessage` ArrayBuffer → `texSubImage2D` | chi phí copy IPC |
| **A** native | tạo HWND con (Win32 `CreateWindowExW`, `WS_CHILD`) trong cửa sổ Tauri; wgpu surface từ raw handle; present trực tiếp | DOM overlay (div tuyệt đối) đặt trên vùng canvas | airspace: overlay có hiện không; z-order khi resize/DPI; input focus |

### 2.3 Kịch bản & ma trận đo (`contracts/bench-scenarios.json`)
| ID | Kịch bản | Mô tả | Gate liên quan |
|---|---|---|---|
| S1 | Slider drag | 600 input @ 60 Hz (10 s), mỗi input → render toàn khung canvas | G1, G2, G3 |
| S2 | Slider drag ½ res | như S1, render ½ độ phân giải, upscale bilinear trong WebGL | G1 (phương án giảm tải) |
| S3 | Pan/zoom | chỉ WebGL transform 10 s, không round-trip Rust | NFR-005 (tham khảo) |
| S4 | Brush dirty-rect (tùy chọn) | vùng 256×256 cập nhật 60 Hz; B ghi vùng con + event rect; C3 gửi vùng con | tham khảo cho M01/U04 |
| S5 | Idle | sink khởi tạo, không input 60 s | G5 |
| S6 | Soak | S1 lặp 5 phút | G6 |
| Độ phân giải | R1 1920×1080 · **R2 2560×1440 (gate)** · R3 3840×2160 (stress) ; DPI 100% (+150% cho R1 trên 1 máy) |
| Máy | M-A Tier A (RTX 3060 hoặc RX 6600+) · **M-B Tier B** (GTX 1650 / Iris Xe / Radeon 680M) · **M-C** i5 gen10 + UHD 630 (máy mục tiêu 01_ARCH §6.2) · M-W WSLg (chỉ C, tham khảo) |
| Mode | B · C1 · C2 · C3 · (A chỉ M-A, S1/S3) |
Lặp: mỗi ô (mode × kịch bản × R × máy) **3 run** + 1 run khởi động bỏ đi. Báo cáo median-của-run cho p50/p95/p99. Tối thiểu bắt buộc trong time-box: S1+S5 ở R2 trên M-B và M-C cho B, C1, C3; còn lại "nếu kịp".

### 2.4 Phương pháp đo
- **E2E** (một đồng hồ, trong JS): `t_in = performance.now()` khi phát input `gen`; `t_present` = timestamp của callback `requestAnimationFrame` **kế tiếp** sau lệnh draw khung có `gen' ≥ gen` (xấp xỉ thời điểm compositor nhận; sai số ≤ 1 vsync — ghi refresh rate). E2E = `t_present − t_in`. Input bị coalesce được tính theo khung đầu tiên chứa `gen' ≥ gen`.
- **Phân rã giai đoạn**: Rust `tracing` span (µs, `Instant`): render, readback (submit→mapped), copy/encode, send; JS `performance.mark`: receive, decode, upload, draw. Hai đồng hồ không đồng bộ → chỉ so sánh trong cùng phía.
- **Đối chiếu present thật (tùy chọn)**: PresentMon trên M-B để kiểm sai số rAF (license gate — Q6).
- **FPS hiển thị**: số khung có `gen` mới được draw mỗi giây.
- **RAM/CPU**: PowerShell `Get-Counter '\Process(*)\Working Set - Private'`, `% Processor Time` lọc theo PID app + cây tiến trình `msedgewebview2.exe` của app; 1 Hz.
- **Điều kiện máy**: cắm sạc, power plan High performance, đóng app nền, màn hình 60 Hz (ghi nếu khác), Windows build, driver GPU, WebView2 runtime version, Tauri version ghi vào JSON.
- **Validation** tách riêng (readPixels làm chậm): 300 khung, kiểm barcode `gen` + checksum vùng 256×256 so với khung tham chiếu tạo trên CPU.

### 2.5 Hợp đồng `PreviewSink` đề xuất
Xem `contracts/preview-sink.md` (trait Rust, interface JS, header 32 B, capability probe). Spike hiện thực tối thiểu để đo; bản chốt đi vào SPEC-F04/IMP-UI-003 sau ADR.

### 2.6 OSS sử dụng
| Thành phần | Vai trò | License | Trong BOM? | Ghi chú |
|---|---|---|---|---|
| Tauri 2.x (+ `tauri::ipc::Channel`, custom protocol) | Shell | Apache-2.0 OR MIT ✔ | ✔ #12 | ghim 2.x |
| wgpu + naga | Render/readback | MIT OR Apache-2.0 ✔ | ✔ #6 | |
| Svelte 5 + Vite | Harness UI | MIT ✔ | ✔ #12 | |
| `turbojpeg` | C2 encode | Unlicense OR MIT ✔; libjpeg-turbo BSD/IJG/Zlib | ✔ #5 | |
| `qoi` (crate) | C1 encode | **?** (MIT OR Apache-2.0 theo hiểu biết, chưa xác minh) | ✘ | license gate |
| `webview2-com`, `windows` | Mode B COM interop | **?** (MIT / MIT OR Apache-2.0, chưa xác minh) | ✘ | thành dependency sản phẩm nếu chọn B |
| `raw-window-handle` | Mode A | MIT/Apache/Zlib **?** | (gián tiếp qua wgpu) | |
| PresentMon | Đo present (tùy chọn) | **?** | ✘ | tool, không phân phối |
| WebView2 Runtime | Webview | Microsoft (Evergreen, cài sẵn Win10/11) | — | ADR-002 |

### 2.7 Ma trận quyết định
Cổng (Gate) G1–G6 theo spec §5; điểm 1–5 × trọng số cho tiêu chí mềm. Mode trượt Gate bắt buộc bị loại (trừ khi chỉ trượt G1 ở R2 nhưng đạt ở S2 ½-res → "đạt có điều kiện").
| Tiêu chí | Trọng số | Gate | B | C1 | C2 | C3 | A (probe) |
|---|---|---|---|---|---|---|---|
| G1 E2E p95 ≤ 33 ms (M-B, R2) | 25 | ✔ | … | … | … | … | … |
| G2 ≥ 30 FPS (M-C, R2) | 15 | ✔ | … | … | … | … | … |
| G3 readback ≤ 8 ms (M-C, R2) | — | ✔ (chung cho mọi mode dùng readback) | … | … | … | … | n/a |
| G4 toàn vẹn pixel | 10 | ✔ (C2: chỉ `gen`) | … | … | … | … | … |
| G5 RAM ≤ +80 MB | 10 | ✔ | … | … | … | … | … |
| G6 soak ổn định | — | ✔ | … | … | … | … | … |
| Overlay DOM/UX tích hợp (crop handle, mask, tooltip) | 10 | | … | … | … | … | … |
| Tương đương Linux dev | 5 | | … | … | … | … | … |
| Độ phức tạp/`unsafe`/phụ thuộc API Windows riêng | 15 | | … | … | … | … | … |
| Bảo trì (độ ổn định API Tauri/WebView2) | 10 | | … | … | … | … | … |
| **Tổng (max 500)** | 100 | | … | … | … | … | … |
**Luật quyết định:**
1. B qua mọi Gate → **MVP = B (Windows) + C tốt nhất (Linux dev & fallback)** — khớp 01_ARCH §6.2; ADR-012 (đề xuất) ghi nhận.
2. B trượt, một biến thể C qua mọi Gate → **MVP = C** (một đường cho mọi nền tảng).
3. Không mode nào qua G1 ở R2 nhưng qua ở S2 (½ res) → chấp nhận chính sách "render ½ khi kéo, full khi thả" + mode có điểm cao nhất; UX xác nhận.
4. Không mode nào qua kể cả S2 → REQ-F02-12: đề xuất CHG đưa Mode A (IMP-GPU-020) lên Phase 1–2 kèm kết quả probe; PM điều chỉnh roadmap.

### 2.8 Lịch time-box
| Ngày | Sáng | Chiều | Cuối ngày |
|---|---|---|---|
| D1 | T-F02-01 harness Rust (renderer + barcode + GPU load + readback ring) | T-F02-02 harness JS (input driver, FrameSource, WebGL2, stats) + C3 | C3 chạy end-to-end, JSON xuất |
| D2 | T-F02-03 Mode B | T-F02-04 C1/C2; T-F02-05 Mode A probe (≤ ½ ngày, song song người khác) | B/C1/C2/C3 chạy trên 1 máy Windows |
| D3 | T-F02-06 chạy ma trận tối thiểu M-B, M-C (+ M-A, M-W nếu kịp) | T-F02-07 phân tích, ma trận, ADR nháp, hợp đồng PreviewSink | Quyết định |

## 3. Contracts
- `contracts/preview-sink.md` — trait/interface/header/probe (nháp).
- `contracts/bench-result.schema.json` — kết quả.
- `contracts/bench-scenarios.json` — kịch bản.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | thống kê (p50/p95/p99, coalescing), decode barcode `gen`, QOI decoder JS (round-trip), validator schema | TC-UNIT-SPKPRV-001…003 |
| Integration | toàn vẹn pixel; fallback B→C3; Mode A probe; device-lost; WSLg; CSP | TC-INT-SPKPRV-001…007 |
| Perf | S1/S2/S3/S5/S6 × mode × R × máy | TC-PERF-SPKPRV-001…004 |
| Golden | n/a (pattern tổng hợp đóng vai tham chiếu) | — |
| E2E | n/a | — |

## 5. Rollout (đầu ra spike)
- Không merge mã harness. PR tài liệu vào `main`: `verification.md`, `report.md`, `docs/04-architecture/adr/ADR-012-preview-sink.md` (status `proposed`), cập nhật BLK-010/RISK-002 trong `05_RISK_BLOCKER_REGISTER.md`, đề xuất chỉnh `04_IMPLEMENTATION_PLAN` (IMP-UI-002 → done by SPEC-F02).
- `contracts/preview-sink.md` là đầu vào cho SPEC-F04 (IPC) và IMP-UI-003; chuyển giao qua spec đó (không tự động có hiệu lực).
- JSON kết quả lưu làm **baseline hiệu năng** đầu tiên cho nightly bench (IMP-FND-009).

## 6. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| Không lấy được `ICoreWebView2_17` qua Tauri 2 `with_webview` | Kiểm sớm D2 sáng; nếu chặn > 3 giờ → ghi "B không khả thi trong time-box", tiếp C |
| SharedBuffer cần post lại mỗi khung (không tái dùng được) | Đo cả biến thể "post mỗi khung" (B') và ghi chi phí |
| rAF không phản ánh present thật | Đối chiếu PresentMon trên M-B (nếu license OK); báo sai số |
| Thiếu máy (BLK-007) | Q3; tối thiểu M-B; nếu thiếu M-C: G2/G3 "không kết luận", quyết định tạm + re-test S1 Sprint 1 |
| Tải GPU giả lập sai lệch | Tham số hóa; chạy 2 mức (8 ms, 15 ms); re-baseline khi IMP-GPU-005/008 xong |
| Mode A ngốn thời gian | Time-box cứng 0,5 ngày, người riêng |
