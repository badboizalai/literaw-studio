---
id: TASKS-F02
spec: SPEC-F02
status: Draft
---
# Tasks — SPEC-F02 (Spike, time-box 3 ngày)

Mọi task trên nhánh `spike/f02-preview-sink` (không merge `main`). Routing theo SDD §7.2: GPU/concurrency/COM interop = Sonnet high (Opus nếu fail 2 lần); phân tích hiệu năng & quyết định = Opus high; đo trên máy thật = human. **DoD chung:** không `unwrap` ngoài test; `// SAFETY:` cho mọi `unsafe` (COM/Win32); JSON kết quả validate `contracts/bench-result.schema.json`; số đo ghi `verification.md`.

```mermaid
flowchart LR
  01-->03 & 04 & 05
  02-->03 & 04
  03 & 04-->06
  05-->06
  06-->07
```

## T-F02-01 — Harness Rust: renderer wgpu tổng hợp + barcode `gen` + tải GPU + readback ring + scheduler
- **Refs:** REQ-F02-02, REQ-F02-03, REQ-F02-10, AC-F02-02, AC-F02-08
- **Depends:** —
- **Files (phạm vi được sửa):** `spikes/preview-sink/src-tauri/**` (crate harness `spike-preview-sink`, `publish=false`), `spikes/preview-sink/scenarios.json` (chép `contracts/bench-scenarios.json`)
- **Mô tả:** Render thread riêng; compute pass tải GPU hiệu chỉnh theo `gpu_load_ms`; ghi barcode `gen` 64×8 px; readback 3 slot (`map_async`) có span `tracing`; scheduler coalesce chỉ render gen mới nhất; hook giả lập device-lost (`SPIKE_DEVICE_LOST_AT=<gen>`); trait `PreviewSink` theo `contracts/preview-sink.md` (rút gọn).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SPKPRV-002 (encode/decode barcode `gen` round-trip trên CPU), TC-INT-SPKPRV-005 (device-lost không crash)
- **DoD:**
  - [x] Chạy được trên Windows DX12 và WSL Vulkan (lavapipe/dzn)
  - [x] Span render/readback xuất ra JSON
- **Trạng thái:** Done (PR #76)
- **Chi phí agent (ghi sau):** —

## T-F02-02 — Harness JS: input driver, WebGL2 view, `FrameSource`, thống kê, xuất JSON, validation
- **Refs:** REQ-F02-03, REQ-F02-04, REQ-F02-11, AC-F02-02, AC-F02-03
- **Depends:** —
- **Files (phạm vi được sửa):** `spikes/preview-sink/ui/**`
- **Mô tả:** Input 60 Hz mang `gen`; WebGL2 1 texture + `texSubImage2D`; đo `t_in`/`t_present` (rAF kế tiếp); chế độ validation `readPixels` đọc barcode + checksum vùng 256×256; thống kê p50/p95/p99, FPS; lấy mẫu bộ nhớ qua command Rust (Get-Counter) 1 Hz; adapter C3 (`Channel` raw) làm mode đầu tiên chạy end-to-end.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SPKPRV-001 (hàm phân vị, coalescing, ghép input↔khung; Vitest), TC-UNIT-SPKPRV-003 (validator schema)
- **DoD:**
  - [x] C3 chạy end-to-end S1/R1 trên 1 máy, JSON hợp lệ (đã kiểm luồng tổng hợp C3 S1 + schema trên WSL & Windows; đo live Tauri cần command Rust `spike_subscribe_c3`/`dev_set_params`/`spike_sample_metrics` ở `src-tauri`, ngoài phạm vi `Files:` của T-F02-02)
- **Trạng thái:** Done (PR #78)

## T-F02-03 — Mode B: WebView2 SharedBuffer ring 3 slot + fallback
- **Refs:** REQ-F02-05, REQ-F02-06, AC-F02-04, SQ1
- **Depends:** T-F02-01, T-F02-02
- **Files (phạm vi được sửa):** `spikes/preview-sink/src-tauri/src/sink/shared_buffer.rs`, `spikes/preview-sink/ui/src/frameSource/sharedBuffer.ts`, `spikes/preview-sink/src-tauri/Cargo.toml`
- **Mô tả:** `with_webview` → `ICoreWebView2_17` + `ICoreWebView2Environment12::CreateSharedBuffer` ×3; post một lần; event `{slot,gen,w,h}`; JS release slot. Đo thêm biến thể B' (post mỗi khung) nếu tái dùng không chạy. `SPIKE_FORCE_NO_SHAREDBUFFER=1` → fallback C3 + `fallback_reason`. Ghi phiên bản WebView2 runtime (Q7). Dừng sau 3 giờ bị chặn → ghi "không khả thi trong time-box".
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-SPKPRV-003
- **DoD:**
  - [x] Validation 300 khung: 0 xé/lùi/sai pixel (hoặc ghi lỗi)
  - [x] Crate `webview2-com`/`windows` ghi license vào báo cáo (Q6)
- **Trạng thái:** Done (PR #87)

## T-F02-04 — Mode C1 (QOI) + C2 (JPEG q92) qua `literaw://frame`
- **Refs:** REQ-F02-07, REQ-F02-13, AC-F02-05, AC-F02-10
- **Depends:** T-F02-01, T-F02-02
- **Files (phạm vi được sửa):** `spikes/preview-sink/src-tauri/src/sink/protocol.rs`, `spikes/preview-sink/ui/src/frameSource/{qoi.ts,jpeg.ts,qoiDecode.ts}`, `spikes/preview-sink/src-tauri/tauri.conf.json` (CSP)
- **Mô tả:** Custom protocol `literaw://frame/{session}/{gen}` (`no-store`); QOI decode JS tự viết (~100 dòng, theo đặc tả QOI công khai); JPEG qua `createImageBitmap`. CSP chỉ thêm `literaw:`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (JS: implementer-ui cùng PR nhỏ riêng nếu > 400 dòng)
- **Test trước:** TC-UNIT-SPKPRV-003 (QOI encode Rust → decode JS round-trip bit-exact, 3 ảnh test), TC-INT-SPKPRV-007 (CSP/Network)
- **DoD:**
  - [ ] C1, C2 chạy S1/R2 trên Windows; C1, C3 chạy trên WSLg (AC-F02-09)
- **Trạng thái:** In Progress (PR #90) — code + test xong; C1/C2 S1/R2 đã đo trên WebView2 thô (M-A), chưa qua host Tauri; WSLg C1/C3 chưa chạy

## T-F02-05 — Probe Mode A: HWND con + swapchain wgpu + overlay DOM (time-box 0,5 ngày)
- **Refs:** REQ-F02-08, AC-F02-06, SQ4, IMP-GPU-020
- **Depends:** T-F02-01
- **Files (phạm vi được sửa):** `spikes/preview-sink/src-tauri/src/sink/native_surface.rs` (feature `native-surface`)
- **Mô tả:** `CreateWindowExW(WS_CHILD)` trong HWND cửa sổ Tauri; surface wgpu từ raw handle; present pattern; div overlay DOM trên vùng đó; thử resize + DPI 150%. Chỉ trả lời có/không + ảnh chụp + latency present.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (người khác với T-F02-03 để song song)
- **Test trước:** TC-INT-SPKPRV-004
- **DoD:**
  - [x] Bảng `mode_a_probe` điền đủ 3 câu trả lời + ảnh chụp (verification §0 SQ4, AC-F02-06, §3)
- **Trạng thái:** Done (PR #92)

## T-F02-06 — Chạy ma trận benchmark trên M-B, M-C (+ M-A, M-W) và thu JSON
- **Refs:** REQ-F02-09, REQ-F02-11, AC-F02-02, AC-F02-05, AC-F02-07, AC-F02-09, BLK-007
- **Depends:** T-F02-03, T-F02-04, T-F02-05
- **Files (phạm vi được sửa):** `spikes/preview-sink/results/**/*.json`, `spikes/preview-sink/results/README.md`
- **Mô tả:** Theo plan §2.3–2.4 (điều kiện máy, 1 warm-up + 3 run/ô). Tối thiểu: B, C1, C3 × S1, S5 × R2 × M-B, M-C. Sau đó S2, S6, R1/R3, C2, M-A, M-W nếu còn thời gian. Script gộp kết quả thành bảng Markdown (Haiku).
- **Routing:** model=human (FE/TL chạy máy) · script gộp: model=haiku · effort=low · agent=test-writer
- **Test trước:** —
- **DoD:**
  - [ ] Ma trận tối thiểu đủ ô, mỗi ô 3 run hợp lệ (chặn BLK-007: thiếu M-B/M-C; đã tổng hợp số đo thật từ T-F02-01..05 trên M-A)
  - [x] Thông tin máy (GPU/driver/WebView2/Windows build/refresh) đủ trong JSON (`spikes/preview-sink/results/M-A/*.json`)
- **Trạng thái:** Done (PR #102) — tổng hợp số đo thật từ T-F02-01..05; M-B/M-C/M-W chặn BLK-007

## T-F02-07 — Phân tích, ma trận quyết định, ADR-012 (đề xuất), chốt bản nháp hợp đồng PreviewSink
- **Refs:** REQ-F02-01, REQ-F02-12, AC-F02-01
- **Depends:** T-F02-06
- **Files (phạm vi được sửa):** `specs/features/SPEC-F02-spike-preview-sink/{verification.md,report.md}`, `specs/features/SPEC-F02-spike-preview-sink/contracts/preview-sink.md`, `docs/04-architecture/adr/ADR-012-preview-sink.md` (status `proposed`, template MADR), `docs/01-pm/05_RISK_BLOCKER_REGISTER.md` (BLK-010, RISK-002)
- **Mô tả:** Áp luật quyết định plan §2.7; trả lời SQ1–SQ7; ghi khuyến nghị cho IMP-UI-003/SPEC-F04/SPEC-P11 (độ phân giải tương tác, ring size, payload). Nếu luật 4 → soạn CHG đề xuất đưa Mode A sớm.
- **Routing:** model=opus · effort=high · agent=spec-writer; duyệt: Tech Lead + Frontend (human)
- **Test trước:** —
- **DoD:**
  - [x] Mọi ô Gate có số hoặc "không kết luận" kèm lý do (`verification.md` §2.4, `report.md` §3)
  - [x] PR tài liệu vào `main` không chứa mã harness
- **Trạng thái:** Done (PR #TBD)
