---
id: PLAN-P11
spec: SPEC-P11
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P11

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline / 1.4 Riêng tư | Đạt | Không mạng; số liệu bộ nhớ, log chỉ có `sessionId`/`imageId` (DEC-025). |
| 2 Không phá hủy | Đạt | P11 chỉ đọc mosaic/params; export ghi qua `RowSink` của P12 (tệp tạm + rename). |
| 3.1 Hiệu năng đo được | Đạt | Ngân sách §5 spec gắn TC-PERF; số đo F01 dùng làm phân rã. |
| 3.4 Không treo UI | Đạt | Decode, dựng pyramid, export chạy ngoài luồng UI; hủy ≤ 200 ms. |
| 4 Chất lượng ảnh | Đạt | Golden tile vs full, preview vs export (NFR-039), tất định (NFR-034). |
| 12.1 Tin cậy | Đạt | Thang suy giảm thay vì crash; device lost < 3 s. |
| 13 SDD | Đạt | `pyramid_types.rs`, `memory_budget.rs`, `memory-budget.json` trước code. |

## 2. Thiết kế
### 2.1 Thành phần
```mermaid
flowchart LR
  OPEN["dev_open_image"] --> EMB["P01 embedded_preview\n→ previewInit URL"]
  OPEN --> DEC["literaw-decoder / P01 unpack\nmosaic u16 (RAM)"]
  DEC --> HALF["half-size superpixel P03\n(halfsize.wgsl, T-P03-06)"]
  HALF --> PYR["PreviewPyramid L1..L4\n(box 2× linear)"]
  DEC -. nền .-> FULL["demosaic L0 theo tile (P03)"]
  PYR --> SEL["LevelSelector"]
  VP["dev_set_viewport"] --> SEL
  SEL -->|"Pyramid(level)"| SCH["P02 RenderScheduler\n(RenderRequest{level, roi, quality})"]
  SEL -->|"L0Tiles"| VR["ViewportRenderer\n(tile 512², LRU 64)"] --> SCH
  SCH --> SINK["F02 PreviewSink\n+ dev://preview-frame"]
  GP["GlobalPasses (1/8)"] --> SCH
  EXP["P12 exp job"] --> TE["TileExporter\n(TilePlanner, 3 giai đoạn)"] --> GP
  TE --> RS["RowSink (P12 encoder)"]
  ML["MemoryLedger / MemoryBudget\n(thang suy giảm)"] -.giám sát.- PYR & VR & TE & SCH
```
Vị trí mã (khớp `01_REPO_STRUCTURE` và mã đã merge — `PipelineGraph`/`NodeCache`/`RenderScheduler` ở `literaw-core::graph`; không tạo crate `literaw-pipeline`): `crates/literaw-core/src/{pyramid/,viewport/,tiles/,export/,memory/}`, `crates/literaw-gpu/shaders/pyramid/downsample2x.wgsl` (half-size tái dùng `crates/literaw-gpu/shaders/demosaic/halfsize.wgsl` của P03), `crates/literaw-app/src/session/{open,residency,frames,thumbnail,recover}.rs`, command IPC trong `crates/literaw-app/src/ipc/commands.rs` (DEC-162).

### 2.2 Chuỗi mở ảnh (REQ-P11-02…05)
1. `dev_open_image` trả ngay `sessionId` + `previewInit.embeddedJpegUrl` (`literaw://preview/{imageId}/{edge}` dùng chung với U02). Ảnh nhúng được giải mã bởi WebView2.
2. Song song: decoder unpack mosaic (F01: 50–600 ms cho 24MP thường gặp; X-T5 ~1,8 s) → upload mosaic u16 lên GPU (24MP: 48 MB, ~15–40 ms PCIe) → half-size superpixel của P03 (Bayer 2×2, X-Trans 3×3 — T-P03-06; P11 không viết kernel binning riêng) → L1 half-size → box 2× → L2, L3, L4.
3. Scheduler chạy đồ thị trên L3 (`final=false`, nhanh) rồi L2 (`final=true`) với params mới nhất (patch nhận trong lúc nạp chỉ tăng `paramsVersion`).
4. Nền: demosaic chất lượng cao theo tile để có L0 khi zoom/export; L1 được thay bằng bản demosaic đầy đủ thu nhỏ khi xong và **luôn phát lại một khung refine** (`gen` mới, `is_final=true`) — chốt CHG-0020: đơn giản, tất định, không cần so sánh "thay đổi nhìn thấy".
5. Ngân sách thời gian 24MP (Tier B): unpack ≤ 600 ms, upload ≤ 40 ms, binning + pyramid ≤ 20 ms, đồ thị L3 ≤ 40 ms, L2 ≤ 150 ms, sink ≤ 30 ms, IPC/khởi tạo session ≤ 100 ms → ≈ 1,0 s (dự phòng 0,5 s).

### 2.3 Chọn level và chất lượng (REQ-P11-06, -13)
- Hàm thuần `select_level` (bảng test). `s = image_px_after_crop / (canvas_css × dpr × zoom_fit_factor)`.
- `auto` → Med cho Tier A/B, Low cho Tier C (tier từ `app_get_info`/FR-176).
- `performance.threads` → xây lại rayon `ThreadPool` dùng chung của pipeline CPU (không ảnh hưởng tokio).

### 2.4 Zoom 100 % (REQ-P11-07…09)
- Lưới tile 512² cố định theo L0 (không phụ thuộc vị trí pan) → tile cache tái dùng khi pan.
- Thứ tự render: khoảng cách tới tâm viewport; tối đa 2 tile đang bay; tile ngoài viewport ±1 hàng prefetch khi rảnh.
- Hiển thị: canvas ghép tile (F02 sink nhận khung viewport đã ghép trên GPU — 1 khung/viewport, không gửi từng tile qua IPC).
- Params đổi: tile cache gắn `params_version`; tile cũ vẫn dùng làm placeholder cho tới khi tile mới xong.

### 2.5 Ngân sách bộ nhớ (REQ-P11-10…12, -25, -26)
- `MachineInfo`: RAM qua `GlobalMemoryStatusEx`; VRAM qua DXGI `IDXGIAdapter3::QueryVideoMemoryInfo` bằng crate `windows` (DEC-053, `cfg(windows)`; lỗi/Linux → ngân sách bảo thủ theo tier), UMA khi `DedicatedVideoMemory < 512 MB` hoặc adapter integrated.
- `MemoryLedger` là bộ đếm nguyên tử theo `Category`; `Reservation` RAII; NodeCache P02 dùng cùng ledger (một nguồn sự thật).
- Thang suy giảm: hàm thuần `next_step(snapshot, budget) -> DegradeStep` (unit test bảng), phục hồi khi < 70 % trong 10 s (tránh dao động).
- `SessionResidency`: LRU theo `touch`; giải phóng chỉ sau flush sidecar của P13 (T-P13-08); `max_sessions` hiệu lực = 1 khi RAM tổng < 12 GiB (Q-P11-06).
- Idle trim: sau 60 s không session → giải phóng cache, `wgpu::Device::poll` + hủy staging; gọi `HeapCompact`/mimalloc collect nếu dùng.

### 2.6 Tile export (REQ-P11-14…22)
- `plan_tiles` trong không gian đầu ra; ánh xạ ngược qua ma trận N17 (crop/rotate/perspective/scale) để tính ROI nguồn + halo nguồn (halo node trước N17 × hệ số scale).
- `GlobalPasses`: dựng ảnh 1/8 từ pyramid L3 (đã có) → chạy node global → texture dùng chung cho mọi tile và cho preview (cache theo `params_hash` section global).
- 3 giai đoạn: 3 `wgpu::Queue` submission xen kẽ với 2 bộ buffer; readback qua `map_async` vào ring 2 dải; thread encode của P12 tiêu thụ dải (kênh bounded 2 → áp lực ngược giữ RAM ≤ 2 dải).
- Tất định: thứ tự tile cố định, không atomics float, reduction theo thứ tự cố định; blue-noise dither của N18 dùng tọa độ tuyệt đối đầu ra (không theo tile) → 512²/1024² cho cùng bit.
- Device lost: `wgpu` `on_uncaptured_error`/`DeviceLost` → `GpuContext::recreate` (F02/P02) → `RowSink::restart`; phát `dev://degraded{reason:'gpu_lost'}` (đổi GPU do người dùng: `'gpu_switch'`, CHG-009).

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Render L0 rồi downscale cho preview | Loại: tốn 192 MB/24MP và chậm (02 §4). |
| Gửi từng tile 100 % qua IPC | Loại: nhiều khung nhỏ qua WebView2 tốn overhead; ghép trên GPU thành 1 khung viewport. |
| Global pass ở 1/4 res | Giữ 1/8 theo 02 §6.3 (VRAM thấp); nâng lên 1/4 nếu TC-GOLD-PYR-001 không đạt p99 ≤ 0,3. |
| Resize ở N19 sau N18 (02 §3) | Loại — **DEC-046**: resize gộp vào resample tuyến tính N17 (Q-P11-09 đã chốt, nhất quán `SPEC-P10`). |

## 3. Contracts
- `contracts/pyramid_types.rs`, `contracts/memory_budget.rs`, `contracts/memory-budget.json`.
- Dùng: SPEC-P02 `contracts/graph_types.rs` (`literaw_core::graph::{Quality, RenderRequest, Roi}`, `tokio_util::sync::CancellationToken`), SPEC-F02 `contracts/preview-sink.md`, SPEC-F04 `contracts/events.md` (thêm `'loading'` qua CHG cộng thêm vào F04 trước T-P11-04 — Q-P11-03), SPEC-P10 `source_bbox` (REQ-P10-16) cho ROI nguồn.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | downsample 2×, `select_level` bảng, `compute_budget`, `next_step` suy giảm, `plan_tiles` proptest, threads | TC-UNIT-PYR-001…005, TC-UNIT-PIPE-004, TC-UNIT-PIPE-005 |
| Integration | nạp không chặn, zoom tile, dirty tile, ledger vs wgpu, thiếu VRAM, residency, RowSink, hủy, device lost, khung tuần tự, thumbnail ưu tiên thấp, không đường dẫn | TC-INT-PYR-001…012, TC-INT-PIPE-009, -010, -012, -014, -015 |
| Golden | tile vs full (cục bộ/global), preview vs export, đa adapter | TC-GOLD-PYR-001…003 |
| Perf | mở 24/61MP, zoom/pan, slider Low iGPU, export render, soak, prefetch | TC-PERF-PYR-001…007 |
| E2E | crossfade ảnh nhúng → render | TC-E2E-PYR-001 |
Bộ dữ liệu: `testdata/raw/` (raw.pixls.us CC0, BLK-002), golden G-PYR 12 ảnh (6 hãng, DEC-022) + 2 ảnh 102MP tổng hợp (ghép tile mosaic) để test tile/ngân sách không cần tệp thật 102MP.

## 5. Rollout
- Feature flag `preview-prefetch` (REQ-P11-27) tắt mặc định tới khi TC-PERF-PYR-007 xanh.
- Settings mới `performance.threads`; `performance.preview_quality` thêm `auto`; migration settings v1 → v2 do U09 sở hữu (CHG-009, DEC-111); P11 chỉ sở hữu khối `performance` (bỏ `gpu_adapter`, `ai_provider`).
- Đo trên runner Windows GPU tự host (Tier B) + WARP trên `windows-latest` cho đường CPU/xác định.

## 6. Rủi ro & spike
- T-P11-01 (0,5 ngày): đo chuỗi mở ảnh thực với LibRaw route B (F01) + wgpu upload trên Tier B và Iris Xe; xác nhận phân rã §2.2 và ngưỡng X-Trans (Q-P11-01).
- F02 verification chưa có số đo; nếu sink Mode C chậm hơn 30 ms/khung, ngân sách mở ảnh giảm dự phòng — theo dõi ở T-P11-01.
- `windows` crate cho DXGI đã vào BOM theo DEC-053 (Q-P11-05) → T-P11-06 chạy `cargo deny check` khi thêm phụ thuộc trực tiếp; fallback: ngân sách bảo thủ theo `wgpu::AdapterInfo` + tier.
