---
id: PLAN-U03
spec: SPEC-U03
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-U03

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Không tài nguyên mạng; readout pixel không log tọa độ kèm đường dẫn. |
| 2 Không phá hủy | Đạt | Mọi thay đổi là patch tham số qua P02; đặt lại có History; "Đặt lại tất cả" có xác nhận + undo. |
| 3.2 Slider tương tác | Đạt (cần đo) | Ngân sách UI ≤ 10 ms trong 33 ms (REQ-U03-05); throttle 1 lời gọi/khung; đo ở T-U03-02 và T-U03-15. |
| 3.4 Không treo UI | Đạt | Không tính toán nặng trên luồng UI; histogram vẽ bằng canvas 2D ≤ 2 ms; curve dùng mẫu engine. |
| 4 Chính xác màu | Không áp dụng | UI không biến đổi pixel; curve vẽ từ `curve_sample`. |
| 5 i18n | Đạt | Nhãn/tooltip từ `ParamMeta.i18n`; số định dạng `Intl`; lint chuỗi cứng. |
| 6.1 Tooltip | Đạt | `ToolKey` cho mọi control; test phủ manifest ↔ catalog. |
| 11 A11y | Đạt | ARIA slider/group, bàn phím cho curve/wheel, tương đương bàn phím cho công cụ trên ảnh. |
| 12.1 Không crash | Đạt | `E_INVALID_ARG` → khôi phục giá trị, 1 toast/lần kéo. |
| 13 SDD | Đạt | Contract (mapping, manifest) trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/develop/
  catalog/catalogStore.svelte.ts     # dev_param_catalog theo sourceKind + apiVersion, cache bộ nhớ
  catalog/manifest.develop.json      # copy contracts/panel-manifest.develop.json
  catalog/coverage.ts                # kiểm phủ manifest ↔ catalog (dùng trong test + dev assert)
  params/paramStore.svelte.ts        # params theo path ($state granular), áp dev://params-changed
  params/commit.ts                   # throttleLatest + coalesceKey + rollback E_INVALID_ARG
  controls/ControlFactory.ts         # ParamMeta → ControlDescriptor
  controls/scales.ts                 # linear, mired, percent, angle (thuần, test được)
  controls/numeric.ts                # parse/format số theo locale (thuần)
  controls/Slider.svelte  NumericField.svelte  Toggle.svelte  Segmented.svelte
  controls/CurveEditor.svelte  curve/{geometry.ts,keyboard.ts}
  controls/ColorWheel.svelte   wheel/{polar.ts,keyboard.ts}
  histogram/Histogram.svelte  histogram/{decode.ts,regions.ts}
  tools/{WbPicker.ts,HslTat.ts,CropTool.ts}   # CanvasTool cắm vào CanvasToolHost (U04)
  panels/{ProfilePanel,BasicPanel,CurvePanel,HslPanel,GradingPanel,DetailPanel,OpticsPanel,CropPanel}.svelte
  panels/register.ts                 # đăng ký PanelRegistry (U01) từ manifest
  WarningBanner.svelte
```
### 2.2 Luồng dữ liệu slider (đường nóng)
```mermaid
sequenceDiagram
  participant P as Pointer/Keyboard
  participant S as Slider ($state local)
  participant C as commit.ts (throttleLatest/rAF)
  participant IPC as dev_set_params
  participant Core as EditSession (P02)
  participant V as Canvas (U04)
  P->>S: pointermove (pos)
  S->>S: value = scale.fromPos(pos); label cập nhật cùng khung
  S->>C: push(path, value, dragId)
  C->>IPC: ≤1/khung {patch, coalesceKey:"path#dragId"}
  IPC->>Core: validate → paramsVersion+1 → render (latest-wins)
  Core-->>V: dev://preview-frame (gen, final=false)
  V-->>V: present ≤ 6 ms
  Core-->>S: dev://params-changed{source:'ui'} (bỏ qua nếu version ≤ local)
```
- Giá trị hiển thị là "optimistic": control giữ giá trị cục bộ trong lúc kéo; `dev://params-changed` với `source:'ui'` và version ≤ version đã gửi bị bỏ qua để tránh giật ngược.
- Kết thúc kéo (`pointerup`): flush ngay giá trị cuối (không chờ rAF), đóng `dragId`.
- `paramStore` lưu params theo path phẳng (`Map<path, $state>`), mỗi control đọc đúng path của nó → cập nhật 120 control là 120 phép gán, không dựng lại cây (REQ-U03-31).

### 2.3 ControlFactory và manifest
- `ControlFactory.describe(meta, override?)` trả `ControlDescriptor{kind, path, toolKey, minLevel, scale, step, min, max, default, neutral, unit, options}`; quyết định `kind` theo bảng `contracts/control-mapping.md` §1.
- Manifest chỉ khai báo **cấu trúc** (panel, nhóm, thứ tự, `widget` ghi đè cho curve/wheel/wb_temp, `scale`), không khai báo số. Test phủ đọc catalog thật (fixture sinh từ Rust bằng `gen-contracts`) để không lệch.
- Panel đăng ký vào `PanelRegistry` (U01) với `paramPaths` = các section trong manifest → U01 tính được "chỉnh sửa ẩn".

### 2.4 Thang hiển thị
- `linear`: pos ∈ [0,1] ↔ value; `mired`: theo P05 plan §2.5 (hàm cung cấp bởi P05 trong `catalog` dưới dạng `scale:'mired'` + tham số); `percent`, `angle` chỉ đổi định dạng.
- Làm tròn theo `step` sau khi đổi thang; pos→value→pos ổn định (property test fast-check).

### 2.5 Histogram
- `dev_get_histogram` mở Channel một lần cho session; core đẩy khung `HISTOGRAM` (4 124 B) khi có khung `final` và tối đa 10 Hz khi interactive (F04 §3). UI giải mã `Uint32Array` không copy, vẽ canvas 2D (đường bao 4 kênh, luma xám) ≤ 2 ms.
- Chỉ báo cháy: `bins[c][255] > 0` hoặc `bins[c][0] > 0` (định nghĩa chờ Q-U03-08).
- Vùng kéo: 5 vùng theo chia của `regions.ts` (0–10 %, 10–35 %, 35–65 %, 65–90 %, 90–100 % — đề xuất UX duyệt); kéo ngang dùng cùng `commit.ts` với path tương ứng.

### 2.6 Curve editor
- Hình học trong không gian [0,1]²; hiển thị 0–255. Kéo điểm: ràng buộc hoành độ giữa điểm kề ± 1/255; khóa đơn điệu ràng buộc tung độ.
- Đường vẽ: gọi `curve_sample(curve)` (≤ 1 ms, P06) mỗi khi điểm đổi, throttle rAF; vẽ polyline 257 điểm. Trong lúc chờ (≤ 1 khung) dùng mẫu cũ.
- Parametric: 4 slider + 3 tay nắm chia vùng dưới đồ thị, dựng từ catalog (`/curve/parametric/*`).
- Bàn phím: `keyboard.ts` thuần (test bảng).

### 2.7 Bánh xe màu
- Tọa độ cực: góc = h (0° ở trên? — dùng quy ước P07: 0° = đỏ ở 3 giờ, chiều ngược kim đồng hồ; ghi trong control-mapping §4), bán kính = s/100. Patch `{h,s}` một lần.
- Vẽ bánh xe: canvas 2D gradient hue tĩnh (cache bitmap), chỉ vẽ lại chấm.

### 2.8 Công cụ trên ảnh
- `CanvasTool` (contracts) nhận sự kiện con trỏ đã đổi sang tọa độ chuẩn hóa khung V (U04 `CanvasToolHost.toImage()`), vẽ lớp handle riêng; U04 không biết logic công cụ.
- Eyedropper: 1 click → `dev_pick_wb`; TAT: pointerdown → `dev_color_sample` (≤ 10 ms), pointermove → `hsl_tat_patch` (hàm thuần IPC không trạng thái) → `commit.ts`.
- Crop: hình học trong khung P (P10); ràng buộc tỉ lệ + `fit_crop`; gửi patch khi thả; preview trong lúc kéo vẽ khung trên ảnh chưa crop (U04 hiển thị toàn khung khi công cụ Crop bật — Q-U04).

### 2.9 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Viết tay từng slider | Loại: lệch range/default với core, trái DEC-012/IMP-TIP-003. |
| Sinh cả bố cục panel từ catalog (không manifest) | Loại: catalog không mang thứ tự/nhóm UX; manifest nhỏ, UX duyệt được. |
| Debounce 16 ms bằng `setTimeout` | Loại: lệch pha với khung hình; dùng rAF + `throttleLatest` (F04). |
| Vẽ curve bằng nội suy JS | Loại: có thể khác PCHIP engine; dùng `curve_sample`. |

## 3. Contracts
- `contracts/devui_types.ts` (kiểu UI thuần; kiểu IPC sinh bởi tauri-specta, không viết tay).
- `contracts/control-mapping.md` (luật).
- `contracts/panel-manifest.develop.json` (dữ liệu cấu trúc).
- IPC: không thêm command; Q-U03-07 có thể thêm `dev_set_view_debug` (chủ sở hữu chờ xác nhận).
- i18n: spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest + fast-check) | factory, thang (round-trip), parse số vi/en, phím slider/curve/wheel, coalesce/throttle, phủ manifest, histogram decode/regions, rollback lỗi | TC-UNIT-DEVUI-001…023, TC-UNIT-UI-001, TC-UNIT-UI-002, TC-UNIT-HIST-001, TC-UNIT-CRV-001 |
| Component (Vitest browser) | Slider/Curve/Wheel render + ARIA + axe | TC-UNIT-DEVUI-019 |
| E2E (Playwright + tauri-driver, Windows) | reset panel/all, histogram kéo, curve bàn phím + NVDA, eyedropper/TAT, LUT, crop, layout ma trận | TC-E2E-DEVUI-001…007, TC-E2E-003, TC-E2E-014, TC-E2E-021 |
| Perf | input→IPC, input→present Tier A/B/C, cập nhật 120 control, mount | TC-PERF-DEVUI-001…004, TC-PERF-PIPE-002 |
| Golden | Không áp dụng (UI) | — |

## 5. Rollout
- Panel của tham số chưa có node (P0x chưa Done) đăng ký với `disabledReasonKey` `common.shell.coming_soon` (U01) để không có control "chết".
- Test phủ catalog ở chế độ cảnh báo tới khi P05–P10 Done (Q-U03-01), sau đó lỗi.
- Không đổi sidecar; không migration.

## 6. Rủi ro & spike
- Spike nhỏ trong T-U03-02 (≤ 0,5 ngày): đo input→IPC và long task với 120 slider Svelte 5 trên WebView2 Windows Tier C (iGPU cũ) trước khi viết các control phức tạp.
- Rủi ro mired: nếu P05 chưa xuất tham số thang qua catalog, tạm hard-code hàm mired trong `scales.ts` (hàm thuần, có test so với bảng P05) và mở CHG cho P02 để thêm `x-literaw.scale`.
- Rủi ro `dev_get_pixel_info` 20 Hz tốn IPC → throttle + bỏ khi không hiển thị readout.
