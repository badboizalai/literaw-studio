# 06 — Kế hoạch kiểm thử hiệu năng — LiteRAW Studio

- **Mục đích:** Đo và bảo vệ các cam kết "nhẹ" và so sánh với Adobe Lightroom Classic trên cùng phần cứng.
- **Phạm vi:** RAM, CPU, GPU/VRAM, độ trễ tương tác, throughput export, khởi động, rò rỉ; trên ma trận phần cứng.
- **Chủ sở hữu:** QA/Release Eng + Tech Lead/Core
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md`, `05_E2E_UAT_PLAN.md`, `../06-research/04_TECH_STACK.md`

---

## 1. Mục tiêu hiệu năng (NFR gốc & mục tiêu nội bộ)

| ID | Chỉ số | Mục tiêu (binding từ brief) | Mục tiêu nội bộ (stretch) |
|---|---|---|---|
| PERF-01 | RAM idle (sau khởi động, chưa mở ảnh) | **< 400 MB** | < 250 MB |
| PERF-02 | Mở RAW → hiển thị preview | **< 1.5 s** (preview/embedded JPEG tức thì < 300ms) | < 0.8 s |
| PERF-03 | RAM peak khi chỉnh 1 ảnh 24–45MP | < 1.5 GB | < 1.0 GB |
| PERF-04 | RAM peak export ảnh 61–102MP (tile) | < 2.5 GB | < 1.8 GB |
| PERF-05 | Slider latency (input → frame hiển thị) preview 2–4MP | p95 <= 33ms (mục tiêu); CI Tier B fail nếu p95 > 66ms | p50 <= 16ms, p95 <= 33ms |
| PERF-06 | Slider latency khi zoom 100% (full-res) | p95 <= 120ms | p95 <= 80ms |
| PERF-07 | Export 100 ảnh 24MP RAW → JPEG 2048px/q90 | Nhanh hơn hoặc bằng LR Classic | <= 0.8× thời gian LR |
| PERF-08 | Khởi động lạnh (app launch → UI tương tác) | < 2.5 s | < 1.5 s |
| PERF-09 | Cuộn lưới thumbnail 10.000 ảnh | >= 30 fps | >= 55 fps |
| PERF-10 | Thời gian tạo thumbnail (embedded) | >= 50 ảnh/s lần đầu (trích embedded JPEG, SSD, Tier B); >= 150 ảnh/s từ cache SQLite (DEC-024) | >= 300 ảnh/s |
| PERF-11 | AI face parsing (1 ảnh, DirectML GPU) | < 1.5 s | < 0.8 s; CPU < 6 s |
| PERF-12 | Kích thước installer | < 120 MB (chưa kèm model AI tùy chọn) | < 80 MB |
| PERF-13 | Rò rỉ: RAM sau 4h soak | tăng < 10% | < 5% |
| PERF-14 | VRAM (4MP preview, đủ node) | < 600 MB; không vượt VRAM trên 4GB GPU | < 400 MB |
| PERF-15 | CPU idle (chưa thao tác) | < 1% | ~0% |
| PERF-16 | Điện năng laptop (iGPU) khi chỉnh 10 phút | Không tệ hơn LR | -20% |

"LR" = Adobe Lightroom Classic bản ổn định mới nhất tại thời điểm đo; ghi rõ phiên bản. Tuân thủ EULA khi công bố benchmark (kiểm tra pháp lý trước khi công bố số liệu so sánh — phối hợp `11-legal`).

## 2. Ma trận phần cứng

| Mã | Cấu hình | Vai trò | Tier |
|---|---|---|---|
| HW-A | Laptop **8GB RAM**, CPU i5-1135G7 / Ryzen 5 5500U, **iGPU** Intel Iris Xe / Radeon Vega, SSD SATA/NVMe | Máy thấp (low-RAM) | Tier-1 (giới hạn ngân sách) |
| HW-B | Desktop i5-10400 / Ryzen 5 3600, 16GB, **GTX 1650 (4GB)** | Gaming cũ, phổ biến VN | Tier-1 |
| HW-C | i5-12400 / Ryzen 5 5600, 16GB, **RTX 3060 (12GB)** | Tầm trung | Tier-1 |
| HW-D | i7-13700 / Ryzen 7 7700, 32GB, **RTX 4070 (12GB)** | Cao cấp | Tier-1 |
| HW-E | Laptop AMD **Ryzen 7 6800U/7840U (Radeon 680M/780M iGPU)**, 16GB | iGPU AMD mạnh | Tier-2 |
| HW-F | Laptop **Intel Arc / Iris Xe 96EU**, 16GB | iGPU Intel | Tier-2 |
| HW-G | Máy 4GB VRAM cũ (GTX 1050/RX 560) | Biên | Tier-2 |
| HW-H (tùy chọn) | Workstation 64GB RAM, ảnh 100MP | Giới hạn trên | Tier-2 |

Mỗi máy: Windows 11 23H2/24H2 (HW-A thêm Win10 22H2), driver mới nhất và một driver "N-1"; chế độ nguồn "Best performance", cắm sạc; tắt antivirus real-time scan thư mục test hoặc ghi nhận; nhiệt độ môi trường ổn định; khởi động sạch (reboot, chờ 5 phút).
Quản lý phần cứng: ưu tiên mua/thuê 3–4 máy chủ lực + nhờ beta tester chạy script benchmark tự động (gói `litraw-bench.exe`) trên máy họ để mở rộng ma trận (opt-in).

## 3. Phương pháp (Methodology)

### 3.1 Nguyên tắc
- **Cùng ảnh, cùng thao tác, cùng máy, cùng điều kiện** cho LiteRAW và LR Classic.
- Mỗi phép đo: **warm-up 3 lần bỏ**, đo **>= 10 lần** (>= 30 cho latency), báo cáo median, p95, min/max, độ lệch chuẩn; loại outlier theo IQR và ghi lại.
- Máy cô lập: tắt update, OneDrive sync, Windows Defender quét (hoặc exclusion cố định), thông báo; nhiệt độ/clock được log (HWiNFO).
- Cache: đo cả **cold** (xóa cache app + `RAMMap` dọn standby list) và **warm**.
- Thiết lập LR "công bằng": catalog mới, Smart Previews tắt/bật ghi rõ, GPU acceleration bật (cấu hình tối ưu của LR), preview 1:1 tắt sinh sẵn nếu so sánh mở ảnh lần đầu.
- Tự động hóa tối đa: script PowerShell + UI automation (AutoHotkey/`pywinauto`) cho LR; WebDriver cho LiteRAW; `LITERAW_BENCH=1` mode headless có thể chạy kịch bản slider/export.

### 3.2 Bộ ảnh benchmark
- B1: 24MP Sony ARW (A7 III) · B2: 26MP Fuji RAF X-Trans (X-T3) · B3: 40MP Fuji X-Trans V (X-T5) · B4: 45MP Canon CR3 (R5) · B5: 61MP Sony ARW (A7R V) · B6: 102MP RAF (GFX100S II) · B7: lô 100 ảnh 24MP hỗn hợp · B8: folder 10.000 ảnh (JPEG+RAW giả lập nhân bản) · B9: lô 200 ảnh chân dung.
- Tất cả có license cho phép dùng (xem `07`).

### 3.3 Kịch bản đo

| Mã | Kịch bản | Cách đo |
|---|---|---|
| BM-01 | RAM idle | Khởi động, chờ 60s, đọc Private Working Set + Commit (PerfMon / `Get-Process`), cộng toàn bộ process con (WebView2 msedgewebview2.exe!) |
| BM-02 | Open time | Từ double-click thumbnail → frame đầu tiên đúng ảnh (đánh dấu bằng `tracing` span + PresentMon thời điểm present); LR: ghi màn hình 240fps/OBS + phân tích frame hoặc UI automation đếm |
| BM-03 | Slider latency | Phát input tổng hợp (SendInput) kéo Exposure/Contrast/HSL 20s; đo thời gian từ input event → present có thay đổi (ETW + PresentMon `MsBetweenDisplayChange`, `MsUntilDisplayed`); tính p50/p95/p99 |
| BM-04 | Export throughput | Export B7 (100 ảnh) → JPEG 2048px q90 sRGB; đo wall-clock, CPU%, GPU%; ảnh/phút |
| BM-05 | Export 61/102MP | Peak RAM + thời gian |
| BM-06 | Cold start | `Measure-Command` + marker "interactive" |
| BM-07 | Thumbnail grid | Cuộn tự động 10k ảnh; FPS (PresentMon), drop frame |
| BM-08 | Soak 4h | Kịch bản ngẫu nhiên có seed; lấy mẫu RAM/VRAM/handles mỗi 30s; kiểm hồi quy tuyến tính (độ dốc) |
| BM-09 | Batch 200 | Sync + export; RAM peak, thời gian |
| BM-10 | AI | Face parsing, denoise: thời gian CPU vs DirectML; RAM/VRAM tăng/giảm khi unload |
| BM-11 | Đa nhiệm | Export nền + chỉnh ảnh khác: độ trễ slider tăng bao nhiêu (mục tiêu < 2×) |
| BM-12 | Power | Laptop: PowerShell `powercfg /energy`, hoặc đo pin %/10 phút cùng độ sáng |

### 3.4 Công cụ

| Mục đích | Công cụ |
|---|---|
| Micro-bench (demosaic, curve LUT, HSL, blur, tile planner) | **criterion** (`cargo bench`), so baseline `--save-baseline main`, cảnh báo > 7% (critcmp) |
| Trace nội bộ | **`tracing`** + `tracing-tracy` → **Tracy Profiler** (CPU zones, GPU zones qua `tracy-client` + wgpu timestamp queries), span chuẩn: `decode`, `demosaic`, `node:<name>`, `present`, `ipc` |
| GPU timing | wgpu `TIMESTAMP_QUERY`, tách thời gian mỗi compute pass |
| Windows trace | **Windows Performance Recorder (WPR) + Windows Performance Analyzer (WPA)**: profile CPU Usage (Sampled), Disk IO, GPU, Memory (heap); xem `Generic Events`; script `wpr -start GeneralProfile -start GPU` |
| Frame/present | **PresentMon** (Intel) → CSV: `MsBetweenPresents`, `MsUntilDisplayed`, `MsInRenderer`; áp dụng cho cả LR (nếu present qua DXGI) |
| Bộ nhớ | **PerfMon**, `Process Explorer`, **VMMap**, `dhat-rs` / `heaptrack` (WSL, Linux), `tasklist`; GPU: **Task Manager GPU memory, `nvidia-smi dmon`, HWiNFO**, `gpu-z` log |
| Tích hợp CI | `xtask bench` xuất JSON → so với `perf-baseline.json` → fail nếu vượt ngưỡng; lịch sử lưu lên dashboard (GitHub Pages / Grafana) |
| Cảm nhận (qualitative) | Quay video 240fps (smartphone) so sánh song song LR vs LiteRAW cho marketing/validate |
| Flame graph | `cargo flamegraph` (WSL), `samply` |

Mẫu span Rust:
```rust
let _s = tracing::info_span!("node", name = "hsl", frame = frame_id).entered();
// ... dispatch compute pass ...
```

```rust
// benches/curve_lut.rs (criterion)
use criterion::{criterion_group, criterion_main, Criterion, black_box};
fn bench(c: &mut Criterion) {
    let curve = lr_curves::Curve::s_curve(0.6);
    c.bench_function("bake_lut_4096", |b| b.iter(|| lr_curves::bake_lut(black_box(&curve), 4096)));
}
criterion_group!(benches, bench); criterion_main!(benches);
```

### 3.5 Cách tính p50/p95
Thu >= 600 mẫu latency/kịch bản; tính phân vị bằng `hdrhistogram`; báo cả phân phối (box/violin). Tách "input-to-render-done" (core) và "input-to-photon" (hiển thị thật, PresentMon + ETW).

## 4. Bảng so sánh mẫu báo cáo (điền khi đo)

| Chỉ số | Máy | LiteRAW | LR Classic | Tỷ lệ | Đạt? |
|---|---|---|---|---|---|
| RAM idle (MB) | HW-A | | | | |
| RAM idle (MB) | HW-C | | | | |
| Open 24MP ARW (s) cold/warm | HW-A/C/D | | | | |
| Open 40MP RAF X-Trans (s) | HW-A/C/D | | | | |
| Slider Exposure p50/p95 (ms) | HW-A/B/C/D | | | | |
| Slider HSL p50/p95 (ms) | | | | | |
| Export 100×24MP (s) | | | | | |
| Peak RAM export 102MP (MB) | | | | | |
| VRAM (MB) | HW-B/C/D | | | | |
| Cold start (s) | | | | | |

## 5. Ngân sách & ngưỡng gate CI

| Gate | Quy tắc |
|---|---|
| Micro-bench (criterion) | Hồi quy > 7% so main → warn; > 15% → fail |
| Smoke perf (CI Windows, WARP) | RAM idle < 350MB (ngưỡng nới); open time không > 1.3× baseline |
| Weekly full (ENV-GPU) | Mọi PERF-xx mục tiêu bắt buộc phải đạt trên máy Tier-1 tương ứng |
| Release | Không hồi quy > 10% so baseline đã ký; có báo cáo so sánh LR đã review |

## 6. Memory / Leak chuyên sâu
- **Soak** (BM-08): 4h, 20k thao tác; đồ thị RAM/VRAM/handle/GDI; độ dốc < 0.5 MB/phút sau 30 phút ổn định.
- **Mở/đóng 1.000 ảnh liên tiếp:** RAM trở về trong ±5% baseline.
- **Bật/tắt AI 50 lần:** model unload giải phóng RAM/VRAM.
- **Đổi ngôn ngữ 200 lần:** không leak (listener).
- **Kiểm tra bằng:** `dhat`, ASAN/LSAN (Linux), Application Verifier / `UMDH` (Windows), `wgpu` resource counters (buffer/texture count), debug assertions `Drop` counters.
- **WebView2:** theo dõi riêng bộ nhớ process WebView (UI Svelte) vì tính cả vào RAM tổng; kiểm tra DOM node count, listener leak (Chrome DevTools protocol).

## 7. GPU Compatibility Matrix (chức năng + hiệu năng)

| GPU | Backend | Pipeline | AI DirectML | Ghi chú |
|---|---|---|---|---|
| Intel UHD 620/Iris Xe | DX12, Vulkan | Chạy preview 2MP | Có thể chậm → CPU | Tier-1 (iGPU) |
| AMD Vega/680M | DX12, Vulkan | | | Tier-2 |
| GTX 1650 | DX12, Vulkan | | Có | Tier-1 |
| RTX 3060/4070 | DX12, Vulkan | | Có | Tier-1 |
| Intel Arc | DX12 | | Có | Tier-2 |
| WARP (software) | DX12 | Rất chậm nhưng đúng | CPU | Fallback/CI |

Với mỗi GPU: chạy bộ smoke (golden fast), parity, perf; ghi lại driver, backend tự chọn, lỗi shader compile, độ trễ biên dịch pipeline lần đầu (shader cache cold/warm — mục tiêu cold < 3s, cache lưu đĩa).

## 8. Phân tích & hành động
- Hồi quy → tạo issue `perf-regression` kèm trace Tracy/WPA, bisect bằng `git bisect run xtask bench-smoke`.
- Nút thắt thường gặp cần kiểm: copy webview, readback GPU→CPU, lock contention cache, demosaic X-Trans, tạo texture mỗi frame, đồng bộ IPC.
- Báo cáo tuần: xu hướng (trend chart), top-3 vấn đề.
- Báo cáo so sánh LR: chỉ công bố nội bộ/marketing sau kiểm tra pháp lý và có phương pháp công khai kèm.

## 9. Lịch
| Mốc | Hoạt động |
|---|---|
| Phase 1 | Thiết lập criterion + tracing + baseline |
| Phase 2–3 | Smoke perf CI; đo slider latency lần đầu |
| Phase 5 | Benchmark đầy đủ vs LR trên HW-A..D; tối ưu |
| Phase 6 | Chạy bench trên máy beta (opt-in) |
| Phase 7 | Báo cáo hiệu năng cuối, ký baseline release |

## 10. Danh mục TC perf SPEC-P04 (CHG-012)
- TC-PERF-COLOR-001: N06/N18 ở L2/L0, đo thời gian xử lý (AC-P04-14, §5 SPEC-P04).
- TC-PERF-COLOR-002: đổi `profile.id` (vd. sang `dcp:<hash>`) → frame mới ≤ 100 ms, Tier B, ảnh 24MP (AC-P04-13; REQ-P04-20; FR-045).
- TC-PERF-COLOR-003: dựng transform moxcms + bake LUT 65³ (CPU) ≤ 150 ms (AC-P04-14; SPEC-P04 tasks T-P04-09).

## 11. Danh mục TC perf SPEC-P05 (CHG-013)
- TC-PERF-TONE-001: criterion theo node, @L2 / @L0, ngưỡng Tier A/B/C: tổng N05–N10 guided @L2 ≤ 6/12/25 ms; N08 guided @L2 ≤ 1.5/4/12 ms, llf @L2 ≤ 6/15/50 ms; N10 @L2 ≤ 3/8/25 ms; giai đoạn H `opposed` @L0 24MP ≤ 4/10/40 ms; VRAM tạm N08 ≤ 24 MB (guided) / ≤ 48 MB (llf) (AC-P05-15, §5 SPEC-P05).
- TC-PERF-TONE-002: slider Basic → frame present, 24MP fit: p95 ≤ 16/33/60 ms (Tier A/B/C) (NFR-004, FR-021).
- TC-PERF-TONE-003: auto WB / auto tone (L3, CPU + readback) ≤ 20/20/40 ms; eyedropper → patch ≤ 10 ms (FR-021, FR-026).

## 12. Danh mục TC perf SPEC-P06 (CHG-0064)
- `TC-PERF-CRV-001`: criterion `curve_sample` ≤ 1 ms CPU (AC-P06-10, REQ-P06-12).
- `TC-PERF-CRV-002`: criterion bake 3 LUT 4096 ≤ 0,2 ms CPU; N09 trong Mega-Pass @L2/@L0 24MP ≤ 0,1/0,8 ms (Tier A), ≤ 0,3/2 ms (Tier B), ≤ 1/8 ms (Tier C), VRAM LUT 48 KiB; e2e kéo điểm curve → frame p95 ≤ 16/33/60 ms (Tier A/B/C) (AC-P06-12, REQ-P06-15).

## 13. Danh mục TC perf SPEC-U06 (CHG-0066)
- `TC-PERF-GUIDE-001`: Mở guide lần đầu tới anchor ≤ 300 ms p95 (Tier B), trang đã tải ≤ 100 ms p95, heap JS tăng thêm ≤ 25 MB (AC-U06-03, §5 SPEC-U06).
- `TC-PERF-GUIDE-002`: Tìm kiếm trên chỉ mục vi đầy đủ (≥ 50 mục) ≤ 100 ms p95 (Tier C) sau debounce 80 ms, 0 long task > 50 ms; nạp lười chỉ mục ≤ 150 ms (AC-U06-06, §5 SPEC-U06).

## 14. Danh mục TC perf SPEC-U07 (CHG-0067)
- `TC-PERF-ONB-001`: Thời gian hệ thống hoàn tất wizard 4 bước (bỏ chờ người dùng) ≤ 6 s Tier B / ≤ 10 s Tier C (AC-U07-03, DEC-103).
- `TC-PERF-ONB-002`: Khởi động khi onboarding đã xong không tải chunk onboarding và tăng thời gian khởi động ≤ 5 ms Tier B (AC-U07-17, REQ-U07-25).

## 15. Danh mục TC perf SPEC-U08 (CHG-0065)
- `TC-PERF-BAT-001`: Đồng bộ nhóm mặc định 200 RAW 24MP (`BATCH-200`, SSD Tier B) → ghi sidecar < 3 s (p95 của 5 lần) (AC-U08-03).
- `TC-PERF-BAT-002`: Tự đồng bộ 50 ảnh khi kéo slider Exposure 10 s → p95 preview ảnh chủ ≤ 33 ms Tier B và tăng ≤ 2 ms so với khi tắt (AC-U08-07).
- `TC-PERF-BAT-003`: *(Hoãn v1.x)* Nhóm theo người `FACE-GROUP-300` ≤ 3 phút (Tier B) / ≤ 12 phút (CPU) (AC-U08-12).
- `TC-PERF-BAT-004`: Retouch hàng loạt 100 ảnh chân dung theo profile mặc định đến khi xuất JPEG 2048 px xong ≤ 15 phút Tier B (AC-U08-14).
- `TC-PERF-BAT-005`: Xuất 100 × 24MP JPEG q90 2048 px trên Tier B ≤ 6 phút, peak working set ≤ 2,5 GB, cuộn lưới ≥ 30 FPS và p95 slider ảnh đang mở ≤ 40 ms (AC-U08-18).
- `TC-PERF-BAT-006`: Khớp phơi sáng/WB (`batch_match`, đường CPU) cho 200 RAW 24MP (`BATCH-200`, SSD Tier B, gồm giải mã proxy) ≤ 20 s (AC-U08-22).
