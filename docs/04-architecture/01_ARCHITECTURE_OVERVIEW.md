# 01 — Tổng quan kiến trúc (Architecture Overview)

- **Mục đích:** Mô tả kiến trúc tổng thể LiteRAW Studio theo C4, process model, IPC, threading, xử lý lỗi.
- **Phạm vi:** Ứng dụng desktop Windows (dev trên WSL Ubuntu 24.04). Không gồm chi tiết thuật toán (xem 02–05).
- **Chủ sở hữu:** Tech Lead / Architect
- **Trạng thái:** Draft
- **Liên kết:** [PROJECT_BRIEF](../PROJECT_BRIEF.md), [02_IMAGE_PIPELINE](02_IMAGE_PIPELINE.md), [04_AI_SUBSYSTEM](04_AI_SUBSYSTEM.md), [05_API_CONTRACTS](../07-engineering/05_API_CONTRACTS.md), ADR-001..010.

## 1. Nguyên tắc kiến trúc
| # | Nguyên tắc | Hệ quả |
|---|---|---|
| P1 | **Core Rust là nguồn sự thật**; UI chỉ là view + input | Mọi logic ảnh, preset, history nằm trong Rust; UI không giữ pixel |
| P2 | **Non-destructive**: ảnh gốc không bao giờ bị ghi | Mọi edit = tham số (sidecar JSON) |
| P3 | **Offline-first**: không request mạng bắt buộc | Mọi dịch vụ phụ trợ có feature flag, thất bại im lặng |
| P4 | **Pipeline là DAG node có cache** | Kéo slider chỉ tính lại node từ điểm thay đổi |
| P5 | **Pixel không đi qua JSON IPC** | Dùng kênh nhị phân / shared buffer |
| P6 | **Mọi tác vụ dài đều hủy được** | `CancellationToken` xuyên suốt, UI không bao giờ đứng |
| P7 | **Graceful degradation** | GPU lỗi → CPU path; AI model thiếu → tính năng ẩn/disable có hướng dẫn |

## 2. C4 — Level 1: System Context
```mermaid
C4Context
  title LiteRAW Studio — System Context
  Person(photog, "Photographer", "Chân dung/cưới/kỷ yếu/du lịch")
  System(app, "LiteRAW Studio", "Desktop app chỉnh RAW + retouch (Windows)")
  System_Ext(fs, "File system", "RAW/JPEG gốc, sidecar .literaw.json, export")
  System_Ext(lr, "Lightroom/ACR presets", ".xmp, .cube LUT (import)")
  System_Ext(cdn, "CDN (Cloudflare R2)", "Update manifest, installer delta, AI models (tùy chọn)")
  System_Ext(lic, "License service (Worker)", "Kích hoạt online tùy chọn; offline vẫn chạy")
  System_Ext(sentry, "Sentry / PostHog", "Crash report & telemetry, opt-in")
  Rel(photog, app, "Sử dụng")
  Rel(app, fs, "Đọc ảnh, đọc/ghi sidecar, export")
  Rel(app, lr, "Import preset")
  Rel(app, cdn, "HTTPS, tùy chọn", "update, model")
  Rel(app, lic, "HTTPS, tùy chọn")
  Rel(app, sentry, "HTTPS, opt-in")
```

## 3. C4 — Level 2: Container
```mermaid
flowchart TB
  subgraph Desktop["LiteRAW Studio (1 máy Windows)"]
    UI["UI Webview (WebView2)\nSvelte 5 + TS + Vite\ni18n, tooltip, guide viewer"]
    subgraph Main["Tauri main process (literaw-app)"]
      CMD["Command layer\n#[tauri::command] + Event bus"]
      SESS["SessionManager\n(ảnh đang mở, history, params)"]
      JOBS["JobScheduler\n(export, batch, thumbnails, AI)"]
    end
    subgraph Core["Rust core crates (in-process libs)"]
      RAW["literaw-raw (LibRaw FFI)"]
      GPU["literaw-gpu (wgpu + WGSL)"]
      COL["literaw-color"]
      AI["literaw-ai (ort + DirectML)"]
      RET["literaw-retouch"]
      PRE["literaw-preset"]
      IO["literaw-io (sidecar, SQLite, codecs)"]
      CORE["literaw-core (graph, params, cache)"]
    end
    SQLITE[("SQLite\nthumbs/index")]
    SIDE[("Sidecar\n.literaw.json")]
    MODELS[("models/*.onnx\n(%LOCALAPPDATA%)")]
  end
  UI <-- "Tauri IPC (JSON) + Channel (binary) + custom protocol" --> CMD
  CMD --> SESS --> CORE
  JOBS --> CORE
  CORE --> RAW & GPU & COL & AI & RET & PRE & IO
  IO --> SQLITE & SIDE
  AI --> MODELS
```
Tất cả "container" Rust là **một process** (thư viện), chỉ có 2 process OS: Tauri host (Rust) và WebView2 (msedgewebview2.exe, do hệ điều hành quản lý). Lý do: tránh chi phí IPC pixel giữa process; crash-isolation cho AI giải quyết bằng `catch_unwind` + tùy chọn worker process ở v1.1 (xem §6.4).

## 4. C4 — Level 3: Component (literaw-core + literaw-app)
```mermaid
flowchart LR
  subgraph app["literaw-app"]
    Cmds["commands/*.rs"] --> SM["SessionManager"]
    Cmds --> JS["JobScheduler"]
    EB["EventBus -> emit()"]
  end
  subgraph core["literaw-core"]
    PS["ParamStore\n(typed params + patch + diff)"]
    HX["HistoryStack\n(undo/redo/snapshot)"]
    GR["PipelineGraph\n(node DAG + dirty tracking)"]
    NC["NodeCache\n(LRU theo bytes, key=hash)"]
    RS["RenderScheduler\n(coalesce, priority, cancel)"]
    PY["PreviewPyramid"]
    TX["TileExporter"]
  end
  SM --> PS --> HX
  PS --> GR --> NC
  RS --> GR
  RS --> PY
  JS --> TX --> GR
  GR -- "node exec" --> gpu["literaw-gpu\nGpuContext, PassBuilder, BufferPool"]
  GR -- "CPU nodes" --> rayon["rayon pool"]
  GR -- "AI nodes" --> ai["literaw-ai\nInferenceService"]
  RS --> EB
```
| Component | Trách nhiệm | Ghi chú |
|---|---|---|
| `SessionManager` | 1 `EditSession` / ảnh đang mở (tối đa 3 để giữ RAM); giữ `ParamStore`, `HistoryStack`, `PipelineGraph` | LRU đóng session cũ |
| `ParamStore` | Cây tham số có type, validate range, `apply_patch(json-merge)`, `diff()` | Schema trong 06_DATA_MODEL |
| `RenderScheduler` | Nhận `RenderRequest{viewport, quality, params_version}`; **coalesce** (chỉ giữ request mới nhất), hủy request cũ | Latest-wins |
| `NodeCache` | Giữ GPU texture trung gian; ngân sách VRAM (§ trong 02) | key = blake3(params_subtree + input_key) |
| `InferenceService` | Hàng đợi AI, VRAM budget, cache mask theo (image_hash, model_id) | xem 04 |
| `JobScheduler` | Hàng đợi export/batch/thumbnail với ưu tiên & giới hạn song song | |

## 5. Process & thread model
```mermaid
flowchart LR
  subgraph P1["Process: literaw.exe (Tauri host)"]
    T0["Main/UI thread (tao event loop)\nchỉ window + IPC dispatch"]
    TA["tokio runtime (multi-thread, 2 workers)\nasync commands, I/O, network"]
    TR["render-thread (1)\nsở hữu wgpu Device/Queue"]
    TG["gpu-poll thread\ndevice.poll(Wait)"]
    TAI["ai-pool (N=1..2 threads)\nort Session::run"]
    TC["cpu-pool (rayon, cores-2)\nLibRaw decode, CPU nodes, encode"]
    TIO["io-pool (4)\nthumbnail, sidecar, SQLite writer (1 thread)"]
  end
  P2["Process: msedgewebview2.exe\nUI Svelte"]
  T0 <--> P2
  TA --> TR & TAI & TC & TIO
```
| Thread | Số lượng | Quy tắc |
|---|---|---|
| Main (tao) | 1 | **Cấm** việc > 2 ms. Chỉ chuyển message |
| tokio | 2 | Command async; không chặn bằng CPU-bound (dùng `spawn_blocking`/rayon) |
| render-thread | 1 | **Duy nhất** submit lệnh wgpu tương tác (tránh lock contention); nhận `RenderJob` qua `crossbeam::channel` |
| ai-pool | 1 (iGPU/VRAM<4GB) hoặc 2 | Tách khỏi render để DirectML không block slider |
| cpu-pool (rayon) | cores−2 (min 2) | decode, đồng bộ CPU nodes, JPEG encode, tile readback |
| io-pool | 4 | SQLite writer riêng 1 thread (WAL) |

### 5.1 Cancellation
- `CancellationToken` (tokio-util) gắn vào mọi `Job`. `RenderScheduler` gán `generation: u64`; mọi node kiểm tra `token.is_cancelled()` giữa các pass (GPU pass không hủy giữa chừng; hủy ở ranh giới pass/tile).
- Kéo slider: UI gửi `develop_set_params` (fire-and-forget, throttle 16 ms ở UI) → scheduler tăng generation, hủy render đang chạy ở preview chất lượng thấp, chạy lại.
- Export/batch: `export_cancel(job_id)`; tile loop kiểm tra token mỗi tile; file dở dang xóa (`.tmp` + atomic rename).
- AI: ort không hủy giữa inference → chia ảnh thành tile (≤1024²) để hủy ở ranh tile; kết quả đến muộn bị bỏ qua nhờ generation check.

### 5.2 Hai chế độ render
| Chế độ | Khi nào | Độ phân giải | Mục tiêu |
|---|---|---|---|
| `Interactive` | đang kéo slider/brush | ≤ 1/2 viewport, node cache bật, skip node đắt (local Laplacian → bản approx) | ≥ 30 FPS @ 2.5MP trên iGPU, ≥ 60 FPS dGPU |
| `Settled` | 120 ms không có input | full viewport, node đủ chất lượng | hội tụ < 250 ms |
| `Full-res (100%)` | zoom 100% | chỉ vùng viewport (tile) từ ảnh full-res | < 500 ms |
| `Export` | xuất | tile-based full-res | xem 02 |

## 6. IPC design
### 6.1 Ba kênh
| Kênh | Công nghệ | Dùng cho | Giới hạn |
|---|---|---|---|
| **Command** | `invoke()` Tauri v2, JSON (serde) | Điều khiển, tham số (< 64 KB) | latency ~0.3–1 ms |
| **Event** | `emit`/`listen` | Tiến độ, thay đổi trạng thái, histogram | không dùng payload > 16 KB |
| **Binary Channel** | `tauri::ipc::Channel<InvokeResponseBody::Raw>` | Thumbnail batch, histogram, mask preview (≤ vài MB) | Raw bytes, không base64 |
| **Preview frames** | xem §6.2 | Khung ảnh preview | trọng tâm |
| **Custom protocol** | `literaw://thumb/{id}`, `literaw://mask/{session}/{mask}` | `<img>` thumbnail, overlay mask | cache HTTP-like, ETag theo version |

Quy tắc: tham số UI → core là **JSON Merge Patch** (RFC 7386; vd. path `exposure.ev` → `{"exposure":{"ev":0.35}}`) chứ không gửi toàn bộ cây; **History** lưu RFC 6902 (JSON Patch) kèm `old` (diff) — (Q-F04, DEC-027). Mỗi mutation trả về `paramsVersion` (u64) để UI loại bỏ phản hồi cũ. Tên command/event/field ở §6.2 theo `07-engineering/05_API_CONTRACTS`.

### 6.2 Đưa preview frame lên UI — đánh giá phương án
| Tiêu chí | A. wgpu surface native (child window / DComp) | B. Shared texture / shared buffer vào webview | C. Compressed frame streaming (custom protocol) |
|---|---|---|---|
| Cách làm | wgpu tạo swapchain trên HWND con đặt cạnh/dưới webview, hoặc DirectComposition visual | WebView2 `SharedBuffer` (`PostSharedBufferToScript`) → `ImageData`/WebGL `texImage2D`; (D3D11 shared handle chưa được WebView2 hỗ trợ import trực tiếp) | Encode (QOI/JPEG/WebP) → `literaw://frame/{n}` → `createImageBitmap` → canvas |
| Copy | 0 (GPU present) | 1 GPU→CPU readback + 1 upload WebGL | readback + encode + decode |
| Băng thông @2560×1440 RGBA8 (14.7 MB) 60 FPS | không đáng kể | ~880 MB/s memcpy: ổn trên desktop, nặng trên laptop | QOI ~100–200 MB/s encode đơn luồng → ~15–25 FPS; JPEG q90 hardware-less ~12 ms → 40+ FPS nhưng artifact |
| Độ trễ thêm | ~0 ms (vsync) | 4–8 ms | 15–40 ms |
| Overlay UI (crop handles, mask, tooltip) | **Khó**: "airspace problem" — webview không vẽ đè lên HWND con được; cần webview trong suốt + DComp ordering, dễ lỗi với WebView2 trong Tauri | Dễ — canvas là phần của DOM | Dễ |
| Chạy trên Linux dev (WSL, webkit2gtk) | Khác hoàn toàn (X11/Wayland) → 2 code path | WebKitGTK **không** có SharedBuffer → dùng fallback C | Chạy được mọi nơi (tốt cho dev & CI) |
| Độ phức tạp / rủi ro | Cao (Tauri v2 chưa có API surface-in-webview ổn định; RapidRAW phải tùy biến) | Trung bình | Thấp |
| Màu | Tự quản lý (swapchain sRGB/P3) | Canvas 2D mặc định sRGB; `colorSpace: 'display-p3'` được hỗ trợ trong WebView2 | như B |

**Khuyến nghị (ADR-005 bổ sung, "PreviewSink" abstraction):**
1. Định nghĩa trait `PreviewSink { fn present(&self, frame: FrameHandle) }` với 3 implementation; chọn bằng capability probe lúc khởi động.
2. **MVP (Phase 1–2): Mode B+C hybrid** — Windows: WebView2 SharedBuffer (RGBA8 hoặc RGBA16F→8 sau tone, dirty-rect nếu có) vẽ vào `<canvas>` bằng WebGL2 (1 texture + shader hiển thị, xử lý zoom/pan GPU phía webview, nên pan/zoom **không cần round-trip** tới Rust). Linux dev/CI & fallback: Mode C (QOI hoặc JPEG q92 qua custom protocol) — cùng interface JS `FrameSource`.
3. **Tối ưu v1 (Phase 5, chỉ khi benchmark chứng minh cần):** Mode A thử nghiệm sau feature flag `native-surface`, chỉ cho vùng canvas chính, overlay vẽ bằng một webview thứ hai trong suốt (Tauri v2 multiwebview). Ngưỡng quyết định: nếu Mode B không đạt ≥ 30 FPS @ 2560×1440 trên máy mục tiêu (i5 gen10 + iGPU) hoặc readback > 8 ms.
4. Giảm tải Mode B: (a) render preview ở độ phân giải **bằng pixel thật của canvas** (không phải ảnh gốc); (b) khi kéo slider dùng ½ độ phân giải rồi upscale ở shader webview; (c) chỉ gửi dirty-rect cho brush; (d) triple-buffer SharedBuffer (3 slot) tránh chờ.

> Rủi ro BLK-ARCH-01: hành vi WebView2 SharedBuffer trong Tauri v2 (cần truy cập `ICoreWebView2_17` qua `with_webview`). **Spike 3 ngày** (IMP-UI-002) trước khi chốt; kế hoạch dự phòng là Mode C đầy đủ.

```mermaid
sequenceDiagram
  participant UI as Svelte UI
  participant CMD as Tauri command
  participant RS as RenderScheduler
  participant RT as render-thread (wgpu)
  participant SB as SharedBuffer ring(3)
  UI->>CMD: develop_set_params(patch) [throttle 16ms]
  CMD->>RS: submit(gen=N, quality=Interactive)
  RS->>RT: RenderJob(gen N)
  RT->>RT: chạy node dirty (cache hit các node trước)
  RT->>SB: readback -> slot k (RGBA8)
  RT-->>UI: event dev://preview-frame {gen:N, slot:k, w,h, version}
  UI->>UI: WebGL texSubImage2D(slot k) + vẽ
  Note over UI,RT: Pan/zoom xử lý hoàn toàn ở WebGL, chỉ gửi preview_set_viewport khi cần độ phân giải mới
```

### 6.3 Histogram, clipping, loupe
GPU compute tính histogram 256×4 (R,G,B,L) → 4 KB → `Channel<Raw>`; throttle 10 Hz. Clipping overlay là uniform trong shader hiển thị, không round-trip.

### 6.4 Cô lập lỗi
- GPU device lost (`wgpu::SurfaceError/DeviceLost`): `GpuContext::recover()` tạo lại device, `NodeCache` clear, render lại; sau 3 lần lỗi/phút chuyển CPU-fallback (chỉ preview, chậm hơn) và hiện toast.
- AI crash (panic trong ort/DirectML driver): `catch_unwind` ở biên `InferenceService`; nếu driver gây abort → v1.1 chuyển AI sang **worker process** `literaw-ai-worker.exe` (stdin/stdout + shared memory). Thiết kế `InferenceService` đã trừu tượng trait `InferenceBackend` để đổi không ảnh hưởng.
- Panic hook: ghi `crash/<ts>.dmp.json` (backtrace, version, GPU info), không ghi đường dẫn ảnh người dùng; Sentry chỉ gửi khi opt-in.

## 7. Error handling
```rust
// literaw-core::error
#[derive(thiserror::Error, Debug)]
pub enum CoreError {
  #[error("decode: {0}")]   Decode(#[from] RawError),
  #[error("gpu: {0}")]      Gpu(#[from] GpuError),
  #[error("ai: {0}")]       Ai(#[from] AiError),
  #[error("io: {0}")]       Io(#[from] std::io::Error),
  #[error("schema: {0}")]   Schema(String),
  #[error("cancelled")]     Cancelled,
  #[error("license: {0}")]  License(LicenseError),
}
```
- Mỗi crate có enum lỗi riêng (`thiserror`); `anyhow` chỉ ở `literaw-app` & tools.
- Biên IPC: `CoreError` → `IpcError { code: "E_DECODE_UNSUPPORTED_CAMERA", message_key: "common.error.decode_unsupported_camera", params: {...}, severity, recoverable }`. **UI dịch bằng `message_key`** (i18n), không hiển thị chuỗi Rust. Danh mục mã lỗi trong 05_API_CONTRACTS.
- Phân loại: `Recoverable` (toast + retry), `Degraded` (tính năng tắt, banner), `Fatal` (dialog + lưu sidecar + khuyến nghị khởi động lại).
- **Auto-save**: params ghi sidecar debounce 1 s (max-wait 2 s) và khi đóng ảnh, không WAL ở MVP; ghi atomic (`.tmp` → rename); giữ `.literaw.json.bak` 1 bản.
- Không `unwrap()/expect()` ngoài test (clippy deny); `panic = "unwind"` ở release để bắt được.

## 8. Cấu hình & bản địa hóa
- Settings: `%APPDATA%/LiteRAW/settings.json` (06_DATA_MODEL). Locale: JSON runtime trong webview (`locales/vi.json`, `en.json`), đổi tức thì không restart; Rust chỉ trả `message_key`.
- Đường dẫn dữ liệu: cache `%LOCALAPPDATA%/LiteRAW/cache`, models `%LOCALAPPDATA%/LiteRAW/models`, logs `%LOCALAPPDATA%/LiteRAW/logs` (xoay vòng 7 ngày, 10 MB).

## 9. Chất lượng phi chức năng → thiết kế
| NFR (mục tiêu brief) | Thiết kế đáp ứng | Cách đo |
|---|---|---|
| RAM idle < 400 MB | Không preload model AI; webview ≈ 150 MB; cache giới hạn; session ≤ 3 | `bench/idle_ram` script (psutil trên Win) |
| Mở RAW < 1.5 s tới preview | Hiện embedded JPEG ngay (≈100–200 ms), demosaic half-size GPU nền → full | criterion + e2e timing log |
| Slider ≥ 30 FPS | node cache + latest-wins + ½ res interactive | benchmark FPS harness |
| Export 100 ảnh 24MP | tile pipeline, 2 ảnh song song, GPU nối tiếp | bench export |
