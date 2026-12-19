---
id: REPORT-F02
spec: SPEC-F02
status: Draft
date: 2026-12-19
---
# Báo cáo spike — SPEC-F02 Preview sink (T-F02-07)

Nguồn số đo duy nhất: `spikes/preview-sink/results/` (README, `M-A/*.json`, `mode_a/*.png`) và `verification.md` (T-F02-01..06, PR #76, #78, #87, #90, #92, #102). Không có số ước lượng. Kết luận: **ADR-012 (đề xuất)**.

## 1. Tóm tắt
- **Khuyến nghị MVP:** Windows = **Mode B** (SharedBuffer ring 3 slot); fallback + Linux dev = **C3** (RGBA thô qua `Channel`); **bỏ C1/C2**; **Mode A không vào MVP**.
- Cơ sở: C1/C2 đo E2E p95 171–175 ms, 15–17 FPS trên M-A (máy mạnh nhất), tức trượt G1 khoảng 5 lần. B có số đo từng chặng nằm trong ngân sách và 0 lỗi pixel trên 300 khung. A không cho DOM vẽ đè lên surface.
- Mức chắc chắn: **tạm thời**. G1/G2/G3 trên M-B/M-C, G5, G6 và S2 chưa có số (BLK-007; harness chưa qua host Tauri). ADR-012 mục 5 ghi điều kiện đảo quyết định.

## 2. Phạm vi đo thực tế
| | M-A | M-B | M-C | M-W |
|---|---|---|---|---|
| B | ring 300 khung (không E2E S1) | — | — | n/a |
| C1, C2 | S1/R2 3/3 run | — | — | — |
| C3 | chưa đo live | — | — | — |
| A | probe | n/a | n/a | n/a |
| S2/S3/S5/S6/R3 | — | — | — | — |

M-A: Ryzen 9 9950X3D, RTX 5070 Ti, driver 32.0.16.2124, Windows 10.0.26300.10251, WebView2 159.0.4402.55, 278 Hz. Mọi số M-A chạy trên controller WebView2 thô, chưa qua `with_webview` của Tauri.

## 3. Ma trận quyết định (plan §2.7)
Ô Gate: số đo, hoặc "KKL" (không kết luận) kèm lý do. Điểm mềm 1–5 là đánh giá kỹ thuật dựa trên mã spike và probe (không phải số đo).

| Tiêu chí | Trọng số | B | C1 | C2 | C3 | A (probe) |
|---|---|---|---|---|---|---|
| G1 E2E p95 ≤ 33 ms (M-B, R2) | 25 | KKL: chưa đo E2E; chặng đo được trên M-A: readback 0.54 + copy 1.42 + publish→release 17.99 ms (p95 từng chặng, không cộng thành E2E) | **Trượt** (M-A 174.9 ms; M-B chưa đo) | **Trượt** (M-A 171.5 ms; M-B chưa đo) | KKL: chưa đo live | KKL: present CPU p95 0.27 ms, latency tới màn hình chưa đo |
| G2 ≥ 30 FPS (M-C, R2) | 15 | KKL: M-C chưa đo; throughput ring M-A 180.8 khung/s | **Trượt** (M-A 17 FPS) | **Trượt** (M-A 15 FPS) | KKL | KKL |
| G3 readback p95 ≤ 8 ms (M-C) | — | KKL: M-C chưa đo; M-A 0.54 ms, AMD iGPU 2.06 ms | như B (chung readback): M-A 1.33 ms | M-A 1.19 ms | như B | n/a |
| G4 toàn vẹn pixel | 10 | Đạt: 300 khung, 0 lỗi từng pixel | Đạt: 62 khung, 0 lỗi (checksum 256×256; chưa đủ 300) | Đạt (chỉ `gen`): 68 khung | KKL: chưa đo live | KKL: không áp dụng readback |
| G5 RAM ≤ +80 MB (S5) | 10 | KKL: S5 chưa đo | KKL | KKL | KKL | KKL |
| G6 soak (S6) | — | KKL: S6 chưa đo | KKL | KKL | KKL | KKL |
| Overlay DOM/UX | 10 | 5 (WebGL trong DOM) | 5 | 5 | 5 | 1 (airspace; chỉ lỗ chữ nhật, không alpha) |
| Tương đương Linux dev | 5 | 2 (Windows-only; Linux lùi C3) | 4 | 4 | 4 (SQ7 chưa đo) | 1 (HWND-only) |
| Độ phức tạp/`unsafe`/API Windows | 15 | 2 (COM, `unsafe`, `ICoreWebView2_17`) | 4 (protocol + decoder JS) | 4 (thư viện C turbojpeg) | 5 (API Tauri công khai) | 1 (Win32 HWND, `SetWindowRgn`) |
| Bảo trì | 10 | 3 (phụ thuộc interface WebView2 theo phiên bản) | 5 | 4 | 5 | 2 |
| **Điểm mềm (40 trọng số, max 200)** | | **120** | 180 | 170 | **195** | 50 |
| **Tổng (max 500)** | | KKL: thiếu G1/G2/G5 | loại (trượt Gate) | loại (trượt Gate) | KKL | KKL |

## 4. Áp luật quyết định
1. Luật 1 (B qua mọi Gate): **chưa xác lập**. G1/G2/G3/G5/G6 KKL; G4 đạt.
2. Luật 2 (một C qua mọi Gate): C1/C2 **loại**; C3 KKL.
3. Luật 3/4 (không mode nào qua G1 ở R2 / S2): **không kích hoạt**, vì chưa chứng minh B và C3 trượt G1. Không soạn CHG đưa Mode A sớm.
4. Quyết định tạm theo plan §6 ("thiếu M-C: quyết định tạm + re-test S1 Sprint 1"): chọn mode đứng đầu khi bỏ các mode đã trượt Gate. B là mode duy nhất có bằng chứng từng chặng trong ngân sách. C3 có điểm mềm cao nhất nhưng không có số đo nào, nên làm fallback. Khác mặc định Q3 ("Mode C"): Q3 giả định C an toàn, số đo C1/C2 bác giả định đó (ADR-012, Hệ quả).

## 5. Khuyến nghị chuyển giao
- **SPEC-F04 (IPC):** event `dev://preview-frame` payload `{sessionId, gen, paramsVersion, slot, w, h, level, final, dirty?}` (B, ≤ 104 B đo được); C3 dùng `Channel` riêng, payload = header 32 B + pixel; command `preview_release_slot` (B). Không cần `literaw://frame` cho preview.
- **IMP-UI-003 (FrameSource/WebGL):** chỉ hiện thực `sharedbuffer` và `channel-raw`; ring **3 slot** (đo: 0 lỗi, busy retry 2136/300 khung ở 180.8 khung/s, nên không cần ring lớn hơn ở R2); validation `gen` giữ lại làm test hồi quy.
- **SPEC-P11 (độ phân giải tương tác):** S2 ½ res chưa đo; không có cơ sở số để bắt buộc ½ res khi kéo. Giữ `level`/`is_final` trong hợp đồng để bật luật 3 nếu B trượt G1 trên M-B.
- **IMP-FND-009:** baseline bench đầu tiên = `results/M-A/*.json` (C1/C2, M-A). B/C3 chưa có baseline E2E.
- **04_IMPLEMENTATION_PLAN:** đề xuất ghi IMP-UI-002 "đã thực hiện qua SPEC-F02" (Q-F02-02), sửa trong PR riêng (ngoài `Files:` của T-F02-07).
- **ADR-013 dòng 4** còn ghi "ADR-012 Accepted 2026-12-17"; cập nhật khi ADR-012 bản này được duyệt (ngoài `Files:`).

## 6. Khoảng trống còn mở
1. BLK-007: M-B, M-C, M-W chưa có. Cần cho G1–G3, SQ2, SQ7.
2. Host Tauri: B (`with_webview`), C3 live, DevTools CSP trong app Tauri chưa chạy.
3. S2, S5, S6, CPU%, B' (post mỗi khung), R3 4K: chưa đo.
4. C2 encode đo không SIMD (thiếu NASM) nên số bi quan. C1 có encode p95 chỉ 13.7 ms nhưng E2E p95 vẫn 174.9 ms, nên encode chậm không phải nguyên nhân duy nhất khiến Mode C trượt.
5. WebView2 tối thiểu hỗ trợ SharedBuffer và Windows 10 22H2 (V-Q7): chưa xác minh.
