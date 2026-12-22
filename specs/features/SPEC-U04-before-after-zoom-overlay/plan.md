---
id: PLAN-U04
spec: SPEC-U04
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-U04

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline | Đạt | Chỉ `literaw://` nội bộ; không tài nguyên mạng. |
| 2 Không phá hủy | Đạt | So sánh/zoom/overlay là trạng thái xem; 0 patch tham số; không ghi sidecar (REQ-U04-14). |
| 3.1/3.4 Hiệu năng | Đạt (cần đo) | Biến đổi texture phía UI; khung Trước chuẩn bị khi rảnh; ≤ 6 ms/khung luồng UI. |
| 4 Chính xác màu | Đạt | Khung Trước dùng cùng pipeline core (golden ΔE00 ≤ 0,5); canvas không chỉnh màu khung (không gamma/tone mapping thêm, `premultipliedAlpha:false`, `colorSpace:'srgb'`). |
| 7.3 Trước/sau cho retouch | Đạt | `base:'pre_retouch'` ở module Retouch. |
| 11 A11y | Đạt | `role=img`, separator, bàn phím, họa tiết cho cảnh báo, reduced motion. |
| 12.1 Không crash | Đạt | Mất GPU/WebGL → giữ khung cuối. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/canvas/
  ImageCanvas.svelte            # WebGL2, layers, aria
  transform.ts                  # ViewTransform thuần: CSS ↔ V ↔ ảnh, zoom quanh điểm, kẹp pan
  zoom.ts                       # preset, bậc, Z toggle
  frames.ts                     # FrameSource (F02) → texture; gen filter; variant before/after
  compare/{compareStore.svelte.ts, Divider.svelte, labels.ts}
  layers/{image.glsl, clipping.glsl, mask.glsl}
  tools/CanvasToolHost.ts
  viewportSync.ts               # dev_set_viewport rAF + settle 120 ms
crates/literaw-app/src/ipc/compare.rs        # dev_compare_set (mở rộng), geom_view_map; khai báo ở ipc/mod.rs (DEC-162)
crates/literaw-core/src/compare/mod.rs       # CompareRequest → RenderRequest variant Before (params = base(params)); khai báo ở lib.rs
```
### 2.2 Biến đổi viewport hai tầng
```mermaid
flowchart LR
  IN[pointer/wheel/keys] --> T[ViewTransform cập nhật]
  T --> GPUUI[WebGL: vẽ texture hiện có theo T (≤ 1 khung)]
  T --> VS[viewportSync: ≤1 dev_set_viewport/khung]
  VS --> CORE[P11 ViewportRenderer: tile/level]
  CORE --> FR[dev://preview-frame (level, roi)]
  FR --> TEX[texture mới + roi] --> GPUUI
```
- Texture mang kèm `roi` (vùng ảnh tương ứng, trường cộng thêm `roi?` của `dev://preview-frame`; vắng = toàn ảnh) và `level`; vẽ bằng ma trận `roi→V→CSS`. Khi T đổi, texture cũ được co giãn ngay (mờ tạm thời), khung mới thay khi tới.
- Zoom quanh điểm: giữ `p_img = T⁻¹(cursor)` bất biến: `T' = translate(cursor)·scale(z')·translate(−p_img)`.
- 100 %: `scale = 1/DPR` CSS px mỗi pixel ảnh; sampler `NEAREST` khi zoom ≥ 100 %, `LINEAR` (mipmap tắt; core đã chọn level) khi < 100 %.

### 2.3 Khung "Trước"
- Core: `CompareState{mode, base}` trong `EditSession`. `params_before = base == original ? DevelopParams::defaults_for(source) ⊕ params.geometry : params ⊕ reset(retouch, heal)` (`literaw_core::params`, đã merge). Render là generation riêng (`variant=Before`) dùng cache node (P02) — node thượng nguồn (decode/demosaic/lens) trùng → rẻ.
- `prepare`: lập lịch ưu tiên thấp sau 500 ms rảnh; cache 1 khung Trước cho viewport hiện tại; khóa cache = (viewport, level, `params_hash(geometry)`, base, `params_hash(mọi section trừ retouch/heal)` khi `pre_retouch`) — khớp `ipc-view.md` §3.
- UI giữ 2 texture (after, before); chia đôi = shader chọn texture theo `x < divider`; cạnh nhau = 2 viewport CSS cùng `ViewTransform` dịch nửa khung; core chỉ 1 viewport (`canvasPx` = một khung) + generation Before trên cùng lưới tile (Q-U04-08).

### 2.4 Overlay
- Cảnh báo cháy/tối: fragment shader trên texture hiển thị: `any(c >= 1.0)` → đỏ + sọc (`mod(gl_FragCoord.x+y, 8) < 3`), `all(c <= 0.0)` → xanh + chấm; không đổi texture gốc.
- Mask: tải R8 từ `literaw://mask/...` (M01) thành texture `R8`; ánh xạ khung O→V bằng ma trận 3×3 + crop từ command `geom_view_map` (U04 sở hữu, tính từ `GeomMap` P10; gọi lại khi `paramsVersion` đổi — xem contract); `red`: `mix(img, maskColor, 0.5·α)`; `bw`: thay ảnh bằng α.

### 2.5 CanvasToolHost
- Lớp DOM `<canvas>` 2D thứ hai cho tay nắm (dễ vẽ chữ/đường), cùng `ViewTransform`. Sự kiện con trỏ: `pointer capture`, chuyển sang `CanvasPointer{u,v}` (khung V chuẩn hóa) → công cụ; `Space` giữ → pan.

### 2.6 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Core ghép chia đôi (API hiện tại `splitAt`) | Loại: mỗi lần kéo thanh chia cần render core, khó ≥ 55 FPS; tăng IPC. |
| Trước = ảnh nhúng JPEG của máy | Loại: khác geometry/màu, không thẳng hàng với chia đôi. |
| Canvas 2D thay WebGL2 | Loại: upload 24MP + overlay shader quá chậm; WebGL2 có sẵn trong WebView2. |

## 3. Contracts
- `contracts/view_types.ts`, `contracts/ipc-view.md`, `contracts/canvas-layers.md`.
- IPC thay đổi cộng thêm (DEC-100, Q-U04-01 đã chốt): `dev_compare_set` (chữ ký mới), `geom_view_map` (U04); `variant`/`roi?` trong `dev://preview-frame` qua CHG cộng thêm F04 (T-U04-06).
- i18n: spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest; điểm ngẫu nhiên từ PRNG có seed — không thêm `fast-check`) | transform round-trip, zoom quanh điểm, kẹp pan, gen filter, compareStore, tool host | TC-UNIT-VIEW-001…015 |
| Integration (Rust) | params_before theo base, cache Trước không vô hiệu khi params khác đổi, export không đổi khi overlay, `geom_view_map` khớp P10 | TC-INT-VIEW-001, TC-INT-VIEW-002, TC-INT-VIEW-003 |
| Golden | khung Trước vs render tham chiếu | TC-GOLD-VIEW-001 |
| E2E (Windows) | 100 % pixel-exact, `Z`, chia đôi pixel, overlay mask thẳng hàng, `\` | TC-E2E-VIEW-001…004, TC-E2E-022, TC-E2E-011, TC-E2E-012, TC-E2E-013, TC-E2E-021 |
| Perf | pan/zoom FPS, `\` latency, present cost, VRAM | TC-PERF-VIEW-001…004, TC-PERF-PYR-002 |

## 5. Rollout
- Cờ `compare-side-by-side` (REQ-U04-11) giữ làm đường lùi (Q-U04-08 đã chốt 1 viewport + variant); chia đôi và giữ `\` là bắt buộc.
- Tier C: không `prepare` tự động (chỉ render khi giữ `\`).
- Không migration dữ liệu.

## 6. Rủi ro & spike
- Spike 0,5 ngày (T-U04-01): đo upload texture 2560×1440 RGBA8 trên WebView2 với hai mode sink của ADR-012/DEC-175 (B SharedBuffer / C3 `Channel` thô) + `texSubImage2D` vs `ImageBitmap`.
- Rủi ro mất WebGL context trên driver cũ → test `WEBGL_lose_context`.
