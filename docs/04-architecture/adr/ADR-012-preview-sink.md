---
id: ADR-012
status: accepted          # có điều kiện: Mode B chỉ bật khi qua cổng đo
date: 2026-12-17
deciders: []              # Tech Lead, Frontend, QA
---
# ADR-012 — Preview sink: Mode C mặc định, Mode B chỉ khi qua cổng, Mode A chỉ thăm dò

## Bối cảnh
RISK-002 / BLK-010: khung hình wgpu phải qua ranh giới tiến trình tới WebView2 (NFR-004 ≤ 33 ms p95). SPEC-F02 đo 3 phương án: A (wgpu native surface), B (WebView2 `SharedBuffer` → WebGL2), C (khung nén/thô qua custom protocol/kênh nhị phân). ADR-005 giữ nguyên, không sửa (Q-F02-01).

## Quyết định
1. **Mode C (biến thể tốt nhất đo được) là mặc định an toàn** cho MVP và cho Linux dev/fallback (Q-F02-03).
2. **Mode B chỉ bật khi qua cổng G2/G3** (cần máy M-B/M-C; thiếu M-C thì G2/G3 ghi "chưa kết luận"). Thiếu WebView2 runtime hỗ trợ SharedBuffer thì tự lùi Mode C (Q-F02-07, REQ-F02-06).
3. **Mode A chỉ thăm dò khả thi ở S0**; không phải đường MVP (IMP-GPU-020).
4. Tên command/sự kiện theo `05_API_CONTRACTS` (`dev://preview-frame`, `dev_set_params`, `dev_set_viewport`) (Q-F02-04). Ngưỡng G5 ≤ 80 MB và luật 1% khung lỗi giữ làm mặc định (Q-F02-05).
5. `webview2-com`, `windows`, `qoi`, PresentMon: dev-only qua license gate; vào BOM chỉ khi Mode B/C-QOI được chọn (Q-F02-06).

## Hệ quả
- (+) Có đường chạy chắc chắn trên mọi máy; B là tối ưu có điều kiện.
- (−) Mode C có thể không đạt 33 ms trên máy yếu → đo lại khi có số Tier B/C thật; quyết định có thể đảo.

## Liên kết
SPEC-F02 (`specs/features/SPEC-F02-spike-preview-sink/`), ADR-005, DEC-003, RISK-002, BLK-010, IMP-UI-003.
