---
id: ADR-012
status: accepted          # chấp nhận 2026-12-19 (CHG-0024), thay bản có điều kiện 2026-12-17; quyết định theo số đo T-F02-07
date: 2026-12-19
deciders: ["Đại diện chủ dự án (orchestrator, ủy quyền 2026-12-19)"]  # Tech Lead, Frontend, QA
---
# ADR-012 — Preview sink: Mode B (SharedBuffer) là đường chính trên Windows, C3 (Channel thô) là fallback, bỏ C1/C2, Mode A không vào MVP

## Bối cảnh và vấn đề
RISK-002 / BLK-010: khung wgpu phải qua ranh giới tiến trình tới WebView2 trong ngân sách NFR-004 (E2E ≤ 33 ms p95). SPEC-F02 đã đo A (wgpu swapchain trên HWND con), B (WebView2 `SharedBuffer` ring → WebGL2), C1 (QOI qua `literaw://frame`), C2 (JPEG q92 qua `literaw://frame`), C3 (RGBA thô qua Tauri `Channel`). ADR-005 giữ nguyên (Q-F02-01).

Bản 2026-12-17 (Q3) đặt mặc định "Mode C tốt nhất đo được là an toàn, B chỉ bật khi qua cổng". Số đo T-F02-04 bác giả định "C an toàn": C1/C2 trượt G1 khoảng 5 lần ngay trên máy mạnh nhất. ADR này cập nhật quyết định theo số đo.

## Yếu tố quyết định
- Cổng G1–G6 (spec §5) và luật plan §2.7; chỉ dùng số đã đo (`spikes/preview-sink/results/`, `verification.md`).
- Overlay DOM (crop handle, mask, tooltip) phải vẽ đè được lên preview.
- Toàn vẹn pixel RGBA8 (Constitution 4.3).
- Một đường chạy được khi thiếu SharedBuffer (REQ-F02-06) và trên Linux dev.

## Số đo dùng để quyết định (M-A: Ryzen 9 9950X3D, RTX 5070 Ti, WebView2 159.0.4402.55; WebView2 thô, chưa qua host Tauri)
| Mode | Số đo | Nguồn |
|---|---|---|
| C1 QOI | E2E S1/R2 p50/p95/p99 = 141.6 / 174.9 / 196.6 ms; 17 FPS; encode p95 13.7, decode JS p95 27.3 ms; 5.7 MB/khung; 0 lỗi pixel (62 khung) | T-F02-04, `results/M-A/c1-s1-r2-median.json` |
| C2 JPEG | E2E p50/p95/p99 = 136.6 / 171.5 / 184.8 ms; 15 FPS; encode p95 72.4 ms (không SIMD), decode p95 14.7 ms; 0 lỗi `gen` (68 khung) | T-F02-04, `results/M-A/c2-s1-r2-median.json` |
| B SharedBuffer | Ring 3 slot tạo + post 1 lần (0.10 ms); 300 khung R2 tái dùng ring, **0 lỗi từng pixel**; present copy p95 1.42 ms; publish→release p95 17.99 ms; 180.8 khung/s; event ≤ 104 B. **E2E S1 chưa đo** | T-F02-03 |
| Readback (chung B/C) | p95 @ 8 ms tải: RTX 5070 Ti 0.54 ms; AMD Radeon iGPU 2.06 ms (ngưỡng G3 8 ms) | T-F02-01 |
| C3 Channel thô | Chưa đo live qua webview (Rust-side Channel 4 MB ≈ 7 GiB/s, không qua webview — T-F04-13) | T-F02-02, SPEC-F04 |
| A native surface | Swapchain: có; resize + DPI 150%: có; present CPU p95 0.18–0.27 ms; **overlay DOM đè lên surface: không** (airspace, chỉ qua lỗ `SetWindowRgn` chữ nhật, không blend alpha) | T-F02-05, `results/mode_a/*.png` |

M-B, M-C, M-W chưa đo (BLK-007); G1/G2/G3 trên máy chuẩn, G5, G6, S2 (½ res) không có số cho mode nào.

## Phương án xem xét
1. **B + C3 fallback** (khuyến nghị).
2. C mặc định (C1 hoặc C2), B chỉ bật khi qua cổng — bản 2026-12-17.
3. C3 một đường cho mọi nền tảng (luật 2).
4. Mode A sớm (luật 4, IMP-GPU-020 lên Phase 1–2).

## Quyết định
Chọn phương án 1:
1. **Windows MVP: Mode B** (ring 3 SharedBuffer, header 32 B, event `{slot,gen,w,h}`, JS release slot). `probe_sink` thử theo thứ tự `SharedBuffer → ChannelRaw`.
2. **Fallback và Linux dev: C3** (RGBA thô qua `Channel`, cùng header). Đây là đường lùi đã nối sẵn cho B (REQ-F02-06), giữ bit-exact và không tốn encode/decode, vốn chiếm phần lớn chi phí C1/C2 đo được. C3 chấp nhận là **chế độ suy giảm**, không cam kết NFR-004 cho tới khi đo.
3. **Bỏ C1/C2 khỏi đường sản phẩm**: trượt G1 (p95 171–175 ms so với 33 ms) và G2 (15–17 FPS so với 30) trên M-A. Suy luận (chưa đo): M-B/M-C yếu hơn M-A nên không có cơ sở kỳ vọng đạt. `qoi` không vào BOM; `literaw://frame` không cần cho preview.
4. **Mode A không vào MVP; luật 4 không kích hoạt** (chưa chứng minh "không mode nào qua G1": B và C3 chưa có E2E). IMP-GPU-020 giữ Phase 5. Hạn chế airspace ghi nhận cho lần xét sau: overlay DOM chỉ khả thi qua lỗ vùng chữ nhật.
5. **Điều kiện chấp nhận (thay "B chỉ bật khi qua cổng" của Q3):** trước khi IMP-UI-003 đóng, đo B và C3 × S1 × R2 qua host Tauri (`with_webview`) trên M-B và M-C, kèm S5/S6 (V-Q3, V-Q5). Nếu B trượt G1 trên M-B: đo S2 ½ res → luật 3 (render ½ khi kéo); vẫn trượt → luật 4, soạn CHG đưa Mode A sớm. Nếu B qua: ADR giữ nguyên.
6. `webview2-com` 0.39.1 (MIT) và `windows` 0.62.2 (MIT OR Apache-2.0) thành dependency sản phẩm → thêm BOM (Q-F02-06); `cargo deny check licenses bans` trên crate spike đã ok.
7. WebView2 runtime: đã xác minh trên 159.0.4402.55 / Windows 10.0.26300. Phiên bản tối thiểu và Windows 10 22H2 chưa xác minh (V-Q7). Runtime thiếu interface → tự lùi C3 (Q-F02-07).
8. Giữ nguyên: tên command/event theo `05_API_CONTRACTS` (`dev://preview-frame`, `dev_set_params`, `dev_set_viewport`; Q-F02-04); G5 ≤ 80 MB và luật 1% khung lỗi (Q-F02-05).

## Hệ quả
- (+) Đường chính là đường duy nhất có số đo từng chặng nằm trong ngân sách và kiểm bit-exact 300 khung.
- (+) Một fallback duy nhất (C3) thay vì ba biến thể C; bớt JS decoder, bớt dependency.
- (−) B dùng COM/`unsafe`, phụ thuộc API WebView2 riêng Windows; Linux dev chạy C3 (SQ7 chưa đo trên WSLg).
- (−) E2E của B và C3 chưa đo; quyết định có thể đảo theo điều kiện ở mục 5.
- (−) Q3 (spec đã Approved) ghi mặc định "Mode C". ADR này thay mặc định đó bằng số đo; nếu người duyệt yêu cầu khớp Q3 theo chữ thì cần CHG cho SPEC-F02.

## Liên kết
SPEC-F02 (`specs/features/SPEC-F02-spike-preview-sink/report.md`, `verification.md`, `contracts/preview-sink.md`), ADR-005, DEC-003, RISK-002, BLK-010, BLK-007, IMP-UI-003, IMP-GPU-020, SPEC-F04, SPEC-P11.
