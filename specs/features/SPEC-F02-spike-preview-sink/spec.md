---
id: SPEC-F02
title: "Spike & ADR: Preview sink (WebView2 SharedBuffer vs custom protocol vs native wgpu surface)"
status: Approved            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Tech Lead (A) · Frontend/UX Engineer (R) · QA (đo đạc)
kind: spike
timebox: 3 ngày làm việc (D3–D5 Sprint 0; D6 dự phòng viết ADR)
refs:
  fr: [FR-028, FR-029]
  us: [US-022, US-031]
  nfr: [NFR-004, NFR-005, NFR-015, NFR-016, NFR-019, NFR-023, NFR-025, NFR-044]
  adr: [ADR-002, ADR-003, ADR-005]
  risk: [RISK-002, RISK-008]
  blk: [BLK-007, BLK-010]
  imp: [IMP-UI-002, IMP-UI-003, IMP-GPU-020]
---
# SPEC-F02 — Spike: Preview sink

## 1. Bối cảnh & mục tiêu
Kéo slider phải thấy ảnh cập nhật ≤ 33 ms p95 (NFR-004), pan/zoom mượt (NFR-005). Core render bằng wgpu trong tiến trình Rust, còn UI là WebView2 (Tauri v2) → khung hình phải "đi qua" ranh giới tiến trình. `01_ARCHITECTURE_OVERVIEW.md` §6.2 đề xuất trait `PreviewSink` với 3 phương án: **A** wgpu native surface (HWND con), **B** WebView2 `SharedBuffer` → WebGL2, **C** khung nén/thô qua custom protocol hoặc kênh nhị phân. Đây là RISK-002 (🔴16) / BLK-010. Spike đo cả ba bằng **một harness và một giao thức benchmark chung** trên máy thật theo tier GPU (NFR-025), rồi chọn phương án cho MVP bằng ma trận quyết định. Đầu ra: báo cáo số đo, ma trận, bản nháp ADR-012 (đề xuất), bản nháp hợp đồng `PreviewSink`/`FrameSource` cho IMP-UI-003.

**Câu hỏi spike:**
- SQ1. Từ Tauri v2 (`with_webview`) có tạo/post/tái dùng WebView2 SharedBuffer (ring 3 slot, JS giữ `ArrayBuffer`) ổn định không?
- SQ2. Mode B có đạt ≥ 30 FPS @ 2560×1440 và readback ≤ 8 ms p95 trên máy mục tiêu i5 gen10 + iGPU (ngưỡng §6.2), và E2E ≤ 33 ms p95 trên Tier B (NFR-004)?
- SQ3. Biến thể Mode C tốt nhất (C1 QOI / C2 JPEG q92 qua `literaw://frame`, C3 RGBA thô qua Tauri `Channel`) đạt đến đâu trên cùng máy? Một mình C có đạt NFR-004 không?
- SQ4. Mode A (wgpu swapchain trên HWND con) có khả thi trong Tauri v2 không, overlay DOM có vẽ đè được không (airspace)? — **chỉ thăm dò khả thi**.
- SQ5. Chi phí RAM (mọi tiến trình, gồm `msedgewebview2.exe`) và CPU của từng mode?
- SQ6. Có giữ nguyên giá trị pixel RGBA8 (không chuyển màu ngầm, không xé hình) qua từng đường không?
- SQ7. Mode C chạy được trên WSLg/WebKitGTK (dev) không?

## 2. Phạm vi
- **Trong phạm vi:**
  - Nhánh `spike/f02-preview-sink` (không merge `main`): app harness Tauri v2 + Svelte 5 tối giản + renderer wgpu tổng hợp (pattern xác định + tải GPU giả lập cấu hình được) + readback ring.
  - Hiện thực tối thiểu: B (SharedBuffer + WebGL2 `texSubImage2D`), C1 (QOI), C2 (JPEG q92), C3 (`Channel` RGBA8 thô), A (probe: HWND con + swapchain wgpu, thử overlay).
  - Giao thức benchmark (plan §2), kịch bản S1–S6, độ phân giải R1–R3, máy M-A/M-B/M-C (+ M-W WSL cho C).
  - Ma trận quyết định, báo cáo, bản nháp ADR-012 (đề xuất), bản nháp `contracts/preview-sink.md`.
- **Ngoài phạm vi (Out of scope):**
  - Pipeline ảnh thật (demosaic, tone…) — dùng tải GPU giả lập; RAW thật thuộc P01–P05.
  - Preview pyramid, tile, cache (SPEC-P11); histogram/clipping (U03); mask overlay (U04).
  - Quản lý màu hiển thị (ICC màn hình, `display-p3`) — chỉ kiểm "không chuyển màu ngầm" ở sRGB (P04/U04).
  - Mode A mức sản phẩm (IMP-GPU-020, Phase 5): spike chỉ trả lời khả thi + số đo sơ bộ.
  - Tối ưu dirty-rect đầy đủ cho brush (chỉ đo 1 kịch bản S4 tùy chọn).
  - macOS/Linux sản phẩm (Linux chỉ là môi trường dev).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F02-01 | Ubiquitous | Spike SHALL được time-box 3 ngày trên nhánh `spike/f02-preview-sink`, không merge vào `main`, kết thúc bằng báo cáo + ma trận quyết định + bản nháp ADR. | Constitution 13.1 |
| REQ-F02-02 | Ubiquitous | Mọi mode SHALL được đo bằng cùng harness, cùng nội dung khung, cùng tải GPU giả lập và cùng giao thức (plan §2) để so sánh được. | RISK-002 |
| REQ-F02-03 | Event | WHEN harness nhận một sự kiện input tổng hợp (slider) mang `gen` tăng dần, hệ thống SHALL render một khung có mã hóa `gen` trong pixel, chuyển qua sink đang chọn và ghi thời điểm từng giai đoạn (input, render xong, readback xong, gửi, nhận, upload, present). | NFR-004 |
| REQ-F02-04 | Event | WHEN chạy chế độ kiểm chứng (validation), hệ thống SHALL đọc lại pixel hiển thị (WebGL `readPixels`) và báo số khung sai pixel, khung xé (2 `gen` trong 1 khung), khung cũ hiển thị sau khung mới. | Constitution 4.3, NFR-034 |
| REQ-F02-05 | Event | WHEN chạy Mode B, hệ thống SHALL dùng ring ≥ 3 SharedBuffer tạo một lần, mỗi khung chỉ gửi thông báo nhỏ (slot, gen, w, h) và JS SHALL không giữ tham chiếu slot đang được Rust ghi (trạng thái slot rõ ràng). | 01_ARCH §6.2, 05_API_CONTRACTS §13 |
| REQ-F02-06 | Unwanted | IF WebView2 runtime không hỗ trợ SharedBuffer (interface không có) hoặc tạo buffer lỗi, THEN harness SHALL tự chuyển sang Mode C và ghi lý do (mô phỏng capability probe của `PreviewSink`). | 01_ARCH §6.2 bước 1 |
| REQ-F02-07 | Event | WHEN chạy Mode C, hệ thống SHALL hỗ trợ ba biến thể C1 (QOI qua `literaw://frame/...`), C2 (JPEG q92 qua `literaw://frame/...`), C3 (RGBA8 thô qua Tauri `Channel`), cùng API JS `FrameSource`. | 05_API_CONTRACTS §13 |
| REQ-F02-08 | Optional | WHERE feature `native-surface` bật, harness SHALL tạo HWND con chứa swapchain wgpu trong cửa sổ Tauri và thử vẽ overlay DOM (crop handle giả) phía trên; spike SHALL ghi khả thi/không + latency present. | 01_ARCH §6.2 bước 3, IMP-GPU-020 |
| REQ-F02-09 | State | WHILE một phiên benchmark chạy, hệ thống SHALL lấy mẫu CPU% và working set (riêng + tổng) của tiến trình app và mọi tiến trình WebView2 con mỗi 1 s. | NFR-015, NFR-016 |
| REQ-F02-10 | Unwanted | IF thiết bị GPU bị mất hoặc readback thất bại trong phiên đo, THEN harness SHALL ghi sự kiện, bỏ khung, tiếp tục phiên và đánh dấu run "không hợp lệ" nếu > 1% khung bị bỏ do lỗi. | NFR-033 |
| REQ-F02-11 | Event | WHEN phiên đo kết thúc, harness SHALL xuất JSON theo `contracts/bench-result.schema.json` gồm cấu hình máy (GPU, driver, WebView2 runtime, Windows build, refresh rate, DPI), tham số kịch bản và thống kê p50/p95/p99. | REQ-F02-02 |
| REQ-F02-12 | Event | WHEN hết time-box, nhóm SHALL điền ma trận quyết định theo luật ở plan §2.7 và đề xuất mode cho MVP + fallback; IF không mode nào đạt cổng G1 trên M-B kể cả ở độ phân giải tương tác ½, THEN nhóm SHALL báo PM/TL trong ngày và đề xuất CHG/ADR đưa Mode A sớm hơn. | RISK-002, BLK-010 |
| REQ-F02-13 | Ubiquitous | Harness SHALL không nới CSP mặc định ngoài việc cho phép scheme `literaw:` cho `img-src`/`connect-src` và không tải tài nguyên từ mạng. | NFR-044, Constitution 1 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F02-01** (REQ-F02-01, REQ-F02-12)
  - Given spike bắt đầu D3, When hết D5, Then có `report.md`, bảng số đo đủ ô cho (mode × kịch bản S1 × R2 × máy M-B, M-C) tối thiểu, ma trận có điểm, bản nháp ADR-012 (đề xuất) và quyết định MVP + fallback; SQ1–SQ7 có câu trả lời.
  - Kiểm chứng: TC-INT-SPKPRV-001 (checklist review)
- **AC-F02-02** (REQ-F02-02, REQ-F02-03, REQ-F02-11)
  - Given harness ở chế độ timing, kịch bản S1 (600 input @ 60 Hz), R2, When chạy 3 lần cho mỗi mode trên mỗi máy, Then mỗi run xuất JSON hợp lệ schema với ≥ 95% input có `t_present` (khung có `gen` ≥ input gen), có p50/p95/p99 E2E và phân rã giai đoạn.
  - Kiểm chứng: TC-PERF-SPKPRV-001, TC-UNIT-SPKPRV-001 (validator schema + hàm thống kê)
- **AC-F02-03** (REQ-F02-04)
  - Given chế độ validation, 300 khung pattern có mã `gen`, When chạy từng mode trên M-B, Then báo cáo số khung sai pixel = 0, khung xé = 0, khung lùi = 0 cho mode được đề xuất; mode nào > 0 bị đánh "không đạt" G4.
  - Kiểm chứng: TC-INT-SPKPRV-002
- **AC-F02-04** (REQ-F02-05, REQ-F02-06)
  - Given Windows có WebView2 Evergreen, When khởi động Mode B, Then tạo đúng 3 SharedBuffer một lần (log), mỗi khung chỉ gửi payload ≤ 256 B; Given biến môi trường giả lập "không hỗ trợ" (`SPIKE_FORCE_NO_SHAREDBUFFER=1`), Then harness rơi về C3 và ghi `fallback_reason`.
  - Kiểm chứng: TC-INT-SPKPRV-003
- **AC-F02-05** (REQ-F02-07)
  - Given cùng kịch bản S1/R2, When chạy C1, C2, C3, Then mỗi biến thể có số đo đủ như AC-F02-02 và cùng code JS `FrameSource` (chỉ khác adapter).
  - Kiểm chứng: TC-PERF-SPKPRV-002
- **AC-F02-06** (REQ-F02-08)
  - Given feature `native-surface` trên M-A, When mở harness, Then báo cáo trả lời: swapchain hiển thị được (có/không), overlay DOM nhìn thấy trên surface (có/không, ảnh chụp), resize/DPI 150% đúng (có/không), latency present p95; time-box Mode A ≤ 0,5 ngày.
  - Kiểm chứng: TC-INT-SPKPRV-004
- **AC-F02-07** (REQ-F02-09)
  - Given kịch bản S5 (idle 60 s sau khởi tạo sink) và S6 (S1 lặp 5 phút), When đo, Then báo cáo RAM tổng (app + WebView2) mỗi mode, chênh so với baseline "không sink", và độ tăng RAM sau 5 phút < 5%.
  - Kiểm chứng: TC-PERF-SPKPRV-003
- **AC-F02-08** (REQ-F02-10)
  - Given lệnh giả lập mất thiết bị (`device.destroy()` hoặc test hook) giữa S1, When tiếp tục chạy, Then harness không crash, ghi sự kiện, run được đánh dấu theo luật 1%.
  - Kiểm chứng: TC-INT-SPKPRV-005
- **AC-F02-09** (SQ7, REQ-F02-07)
  - Given WSLg (WebKitGTK), When chạy C1/C3 kịch bản S1 R1, Then hiển thị đúng (validation 0 lỗi) và ghi số đo tham khảo (không dùng cho quyết định Windows).
  - Kiểm chứng: TC-INT-SPKPRV-006
- **AC-F02-10** (REQ-F02-13)
  - Given `tauri.conf.json` của harness, When review, Then CSP chỉ thêm `literaw:` vào `img-src`/`connect-src`; không request mạng ngoài (kiểm DevTools Network trống ngoại trừ `literaw:`/`ipc:`).
  - Kiểm chứng: TC-INT-SPKPRV-007

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu (cổng quyết định) | Cách đo | TC |
|---|---|---|---|
| G1 — E2E input→present p95, S1, R2, M-B (Tier B) | ≤ 33 ms (NFR-004) | JS `performance.now()` + rAF (plan §2.4) | TC-PERF-SPKPRV-001 |
| E2E p95, S1, R2, M-A (Tier A) | ≤ 16 ms (NFR-004 Tier A, tham khảo) | như trên | TC-PERF-SPKPRV-001 |
| G2 — FPS hiển thị duy trì, S1, R2, M-C (i5 gen10 + iGPU) | ≥ 30 FPS | đếm khung present/giây, median | TC-PERF-SPKPRV-001 |
| G3 — Readback GPU→CPU p95, R2, M-C | ≤ 8 ms | `tracing` span map_async→mapped | TC-PERF-SPKPRV-001 |
| G4 — Toàn vẹn pixel (validation) | 0 khung sai/xé/lùi | REQ-F02-04 | TC-INT-SPKPRV-002 |
| G5 — RAM tăng thêm do sink (R2, S5) | ≤ 80 MB so với baseline (đề xuất — Q5) | working set tổng | TC-PERF-SPKPRV-003 |
| G6 — Rò rỉ/ổn định S6 5 phút | tăng RAM < 5%, 0 crash | lấy mẫu 1 Hz | TC-PERF-SPKPRV-003 |
| Pan/zoom WebGL (S3) | ≥ 55 FPS (NFR-005, tham khảo) | rAF | TC-PERF-SPKPRV-004 |
| CPU% tổng khi S1 (M-C) | ghi nhận (so sánh giữa mode) | perf counters | TC-PERF-SPKPRV-003 |
| Độ chính xác màu | Pixel RGBA8 bit-exact (sRGB, không chuyển màu) | validation | TC-INT-SPKPRV-002 |

## 6. UX, i18n, tooltip, hướng dẫn
- Harness không phải UI sản phẩm: nhãn debug tiếng Anh, **không** commit vào `ui/` sản phẩm, không key i18n.
- Kết quả ảnh hưởng UX: độ mượt slider/zoom (FR-028, FR-029); khuyến nghị "độ phân giải tương tác ½ khi kéo" (01_ARCH §6.2 4b) sẽ được đo ở S2 để UX quyết định.
- A11y: n/a.

## 7. Dữ liệu & hợp đồng
- `contracts/preview-sink.md` — bản nháp trait Rust `PreviewSink`, interface JS `FrameSource`, header SharedBuffer 32 B, payload sự kiện khung, capability probe.
- `contracts/bench-result.schema.json` — định dạng kết quả benchmark.
- `contracts/bench-scenarios.json` — định nghĩa kịch bản S1–S6, độ phân giải, tải GPU, số lần lặp.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (repo/CI) — có thể song song trên nhánh spike; **BLK-007** (máy test GPU): cần tối thiểu M-B (GTX 1650 hoặc Iris Xe/Radeon 680M — Tier B) và M-C (i5 gen10 + iGPU) trước D3; M-A khuyến nghị.
- Rủi ro: API WebView2 SharedBuffer qua `with_webview` khác giữa phiên bản Tauri 2.x/WebView2 runtime; đo latency trong webview có sai số rAF/vsync (±1 khung); GitHub runner không có GPU → không đo được trên CI; tải GPU giả lập không đại diện pipeline thật (hiệu chỉnh theo IMP-GPU-005 sau).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — ADR-005 đã "Accepted" và `01_ARCHITECTURE_OVERVIEW` §6.2 xếp Mode A vào Phase 5 (IMP-GPU-020), trong khi `05_IMPLEMENTATION_MASTER_PLAN` S0 ghi "3 phương án… → ADR-005 Accepted". Đề xuất: kết quả spike ghi vào **ADR mới ADR-012 (đề xuất)** "Preview sink" thay vì sửa ADR-005; Mode A chỉ probe khả thi ở S0. — Tech Lead — D3 Sprint 0 → **Chốt 2026-12-17:** Kết quả ghi vào ADR-012 mới; không sửa ADR-005; Mode A chỉ thăm dò khả thi ở S0.
- [x] Q2 — `04_IMPLEMENTATION_PLAN` đặt IMP-UI-002 ở P1/S2 phụ thuộc IMP-GPU-001, mâu thuẫn spec map (F02 ở S0). Đề xuất: spike S0 dùng renderer tổng hợp (không cần GPU-001); IMP-UI-002 trong plan đổi thành "đã thực hiện qua SPEC-F02". — Tech Lead + PM — D3 Sprint 0 → **Chốt 2026-12-17:** Spike S0 dùng renderer tổng hợp (không cần IMP-GPU-001); IMP-UI-002 coi là đã thực hiện qua SPEC-F02.
- [x] Q3 — BLK-007: chưa có máy Tier B/C. Ai cung cấp, trước ngày nào? Nếu thiếu M-C, cổng G2/G3 không kết luận được. — PM — D2 Sprint 0 → **Chốt 2026-12-17:** Mặc định: PM cấp máy M-B/M-C trước D2 Sprint 0; nếu thiếu M-C, G2/G3 ghi 'chưa kết luận' và MVP chọn Mode C (biến thể tốt nhất đo được) làm mặc định an toàn, Mode B chỉ bật khi qua cổng.
- [x] Q4 — Tên sự kiện/command không thống nhất: `dev://preview-frame`, `dev_set_params`, `dev_set_viewport` (05_API_CONTRACTS) vs `preview://frame`, `develop_set_params`, `preview_set_viewport` (01_ARCH §6.2 sơ đồ). Đề xuất theo 05_API_CONTRACTS. — Tech Lead — trước SPEC-F04 → **Chốt 2026-12-17:** Theo 05_API_CONTRACTS (`dev://preview-frame`, `dev_set_params`, `dev_set_viewport`).
- [x] Q5 — Ngưỡng G5 (≤ 80 MB) và luật 1% khung lỗi là đề xuất của spec; cần TL/QA xác nhận. — Tech Lead + QA — D3 Sprint 0 → **Chốt 2026-12-17:** Giữ ngưỡng G5 ≤ 80 MB và luật 1% khung lỗi làm mặc định; TL/QA xem xét lại khi có số đo.
- [x] Q6 — Crate/tooling ngoài BOM cho harness: `webview2-com`, `windows` (Microsoft), `qoi`, PresentMon (tùy chọn) — cần license gate dev-only; nếu Mode B được chọn, `webview2-com`/`windows` thành dependency sản phẩm → thêm BOM. — Tech Lead — D3 Sprint 0 → **Chốt 2026-12-17:** Harness dùng `webview2-com`, `windows`, `qoi`, PresentMon dev-only qua license gate; thêm vào BOM chỉ khi Mode B/C-QOI được chọn.
- [x] Q7 — Phiên bản WebView2 runtime tối thiểu hỗ trợ SharedBuffer và hành vi trên Windows 10 22H2 (NFR-022) cần xác minh trong spike và ghi vào ADR. — Frontend — D5 Sprint 0 → **Chốt 2026-12-17:** Mặc định yêu cầu WebView2 runtime hỗ trợ SharedBuffer, thiếu thì tự lùi Mode C (REQ-F02-06).
