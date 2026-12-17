---
id: SPEC-U03
title: Develop — panel chỉnh sửa và control sinh từ danh mục tham số (slider reset/nhập số, histogram, curve editor, bánh xe màu)
status: Draft
version: 0.1
owner: Frontend/UX Engineer (A, R) · UX Lead (C — tương tác, a11y) · Tech Lead (C — IPC/hiệu năng) · Imaging Lead (C — ánh xạ thang slider) · QA (C)
refs:
  fr: [FR-021, FR-022, FR-023, FR-024, FR-025, FR-026, FR-027, FR-031, FR-032, FR-034, FR-035, FR-036, FR-037, FR-038, FR-042, FR-043, FR-044, FR-045, FR-047, FR-048, FR-050, FR-051, FR-054, FR-057, FR-058, FR-155]
  us: [US-014, US-015, US-016, US-017, US-018, US-021, US-023, US-034, US-036, US-037, US-044, US-025, US-027]
  nfr: [NFR-004, NFR-025, NFR-026, NFR-051, NFR-052, NFR-053, NFR-054, NFR-056, NFR-057, NFR-058]
  adr: [ADR-003, ADR-008]
---
# SPEC-U03 — Panel Develop và control: slider (reset, nhập số), histogram, curve editor, bánh xe màu

> Thuật ngữ & nguồn: `docs/05-ux/02_DESIGN_SYSTEM.md` (CMP-01 Slider, CMP-02 Ô nhập số, CMP-03 Histogram, CMP-04 Đường cong, CMP-05 Bánh xe màu, CMP-11 Banner, §4 trạng thái, §5 a11y), `01_UX_PRINCIPLES_IA.md` (§2 tiết lộ dần, §3 module Chỉnh sửa, §5.1 wireframe, §6 phím tắt), `03_TOOLTIP_SYSTEM_SPEC.md` (TT-06, TT-07). Hiến chương Điều 3.2, 3.4, 5, 6.1, 11. Nền tảng: SPEC-F04 (IPC, `throttleLatest`, kênh nhị phân), SPEC-F05 (`t()`, `HelpTip`, `use:help`, lint), SPEC-U01 (`PanelRegistry`, `ShortcutRegistry`, `UiLevel`), SPEC-P02 (`dev_param_catalog`, `ParamMeta`, `dev_set_params`, coalesce History). Ngữ nghĩa tham số thuộc SPEC-P05…P10 — spec này **không** đổi toán. Quyết định áp dụng: DEC-007, DEC-010, DEC-011, DEC-023, DEC-028, DEC-041, DEC-058, DEC-059.

## 1. Bối cảnh & mục tiêu
Module Chỉnh sửa có ~120 tham số (P05–P10). Nếu mỗi slider được viết tay, ta sẽ có sai lệch khoảng giá trị, mặc định, đơn vị, tooltip giữa UI và core — đúng loại lỗi mà "Rust là nguồn sự thật" (DEC-012) muốn loại bỏ. Spec này định nghĩa: (1) **nhà máy control** dựng slider/toggle/select từ `ParamMeta` của `dev_param_catalog` theo một **manifest panel** khai báo thứ tự/nhóm; (2) hành vi chuẩn của slider (kéo, nhấp đúp đặt lại, nhập số kiểu Việt, phím, cuộn) với độ trễ đạt NFR-004; (3) bốn control chuyên dụng không sinh được tự động: histogram, curve editor, bánh xe màu 3 vùng + Global, và công cụ chấm trên ảnh (eyedropper WB, TAT HSL); (4) các panel Develop (Hồ sơ/LUT, Cơ bản, Đường cong, HSL, Color grading, Chi tiết, Quang học, Crop) đăng ký vào `PanelRegistry` của U01. Người hưởng lợi: người mới (control nhất quán, tooltip đầy đủ) và người chuyên (phím tắt, nhập số, độ trễ thấp).

## 2. Phạm vi
- Trong phạm vi:
  - `ControlFactory`: `ParamMeta` → control (`Slider`, `Toggle`, `Segmented`/`Select`, `CurveEditor`, `ColorWheel`, `PointsReadonly`) theo bảng ánh xạ `contracts/control-mapping.md`; thang hiển thị (tuyến tính, mired cho Nhiệt độ, phần trăm, độ) và định dạng số `Intl` theo locale.
  - Manifest panel Develop (`contracts/panel-manifest.develop.json`): panel → nhóm → path tham số, `minLevel` lấy từ `ParamMeta.tier`; kiểm tra **phủ danh mục** trong CI.
  - Slider CMP-01: kéo, Shift chậm, nhấp đúp đặt lại, chấm "đã chỉnh", vạch giữa slider hai chiều, nền gradient (Nhiệt độ, Sắc độ, Hue); ô nhập số CMP-02 (dấu `,` và `.`, Enter/Esc, kẹp + báo nhẹ, kéo ngang trên nhãn); phím mũi tên/PageUp/PageDown/Home/End; cuộn chuột có điều kiện.
  - Gom một lần kéo thành **một** bước History (`coalesceKey`), gửi tối đa 1 `dev_set_params`/khung hình (`throttleLatest`).
  - Đặt lại theo panel/nhóm (`dev_reset_params{scope:'section'}`) và "Đặt lại tất cả" có xác nhận (FR-155).
  - Histogram CMP-03 (RGB + Luma, 256 bin qua Channel `kind=1`), tam giác cảnh báo cháy/tối (bật overlay của U04), đọc giá trị RGB dưới con trỏ, kéo trực tiếp trên vùng histogram.
  - Curve editor CMP-04 (điểm ≤ 16, kênh RGB/R/G/B, parametric 4 vùng + 3 điểm chia, Fade/nâng điểm đen, khóa đơn điệu, vẽ bằng `curve_sample` của P06, histogram nền).
  - Bánh xe màu CMP-05 (Tối/Giữa/Sáng + Global, Blending, Balance, nhập số H/S/L, bàn phím).
  - Công cụ trên ảnh qua `CanvasToolHost` của U04: eyedropper WB (`dev_pick_wb`), TAT HSL (`dev_color_sample` + `hsl_tat_patch`), tương tác khung crop/straighten (P10 `geom_*`).
  - Nút Tự động (`dev_auto_tone`, 1 bước History), preset WB, nhập/xóa LUT (kéo-thả `.cube`).
  - Slot banner cảnh báo (CMP-11) ở đầu panel phải cho cảnh báo Develop (cháy sáng, preset mạnh) — nội dung/luật từ R06/F05.
- **Ngoài phạm vi (Out of scope):**
  - Toán/thang tham số và key i18n của tham số (P05–P10 cung cấp nội dung 4 trường); hệ tooltip 3 tầng (F05 khung, U05 nội dung/media).
  - Canvas, zoom, trước/sau, overlay cháy sáng và mask trên ảnh (U04); vùng mask và slider điều chỉnh cục bộ (M01 — dùng lại `ControlFactory`).
  - Panel Retouch/Hiệu ứng/Preset/Xuất (R0x, L0x, P12) — chỉ được phép tái sử dụng control của spec này.
  - Point Color (FR-040, v1), bảng "Tông da" (FR-041, v1), Curve Luma (Q-P06-01), loupe 1:1 nhúng trong panel Chi tiết (thay bằng nút "Xem 100 %", xem Q-U03-06).
  - Tùy chỉnh phím tắt (U09), copy/paste/sync thiết lập (U08).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U03-01 | Ubiquitous | Mọi control tham số Develop SHALL được dựng bởi `ControlFactory` từ `ParamMeta` (path, kind, default, defaultRgb, neutral, min, max, step, unit, options, i18n, tier) nhận qua `dev_param_catalog(sourceKind)`; UI SHALL không khai báo lại khoảng giá trị, bước, mặc định hay đơn vị của tham số ở mã Svelte/TS. | REQ-P02-21, FR-031, FR-032, IMP-TIP-003 |
| REQ-U03-02 | Ubiquitous | Panel Develop SHALL được mô tả bằng manifest (panel → nhóm → path, `widget` ghi đè tùy chọn, `scale` hiển thị); mỗi path lá có `i18n ≠ null` và `tier` của catalog SHALL xuất hiện đúng một lần trong manifest Develop hoặc trong danh sách sở hữu bởi spec khác (`ownedElsewhere`); CI SHALL fail khi có path thừa, thiếu hoặc trùng. | Constitution 6.1, IMP-UI-006 |
| REQ-U03-03 | Ubiquitous | `minLevel` của mỗi control SHALL bằng `ParamMeta.tier` (`oneclick < basic < advanced`) và việc ẩn/hiện SHALL đi qua `PanelRegistry` của U01 (control con, luật §1.4 `panel-registry.md`); đổi chế độ SHALL không phát patch tham số. | FR-030, REQ-U01-05 |
| REQ-U03-04 | Event | WHEN người dùng kéo slider, hệ thống SHALL cập nhật nhãn giá trị trong cùng khung hình và gửi `dev_set_params` qua `throttleLatest` (≤ 1 lời gọi/animation frame, luôn gửi giá trị cuối) với `coalesceKey = "<path>#<dragId>"` để cả lần kéo tạo đúng 1 bước History. | NFR-004, REQ-F04-18, TC-UNIT-UI-002, FR-150 |
| REQ-U03-05 | Ubiquitous | Độ trễ từ sự kiện input slider tới khung preview hiển thị SHALL ≤ 33 ms p95 Tier B, ≤ 60 ms Tier C, ≤ 16 ms Tier A ở preview fit-screen 24MP; phần do UI chịu SHALL ≤ 4 ms p95 (input → lệnh IPC rời luồng UI) cộng ≤ 6 ms p95 (khung nhận → present), và trong khi kéo SHALL không có long task > 50 ms trên luồng UI. | NFR-004, DEC-023, Constitution 3.2 |
| REQ-U03-06 | Event | WHEN người dùng nhấp đúp vào slider (track, núm hoặc nhãn) hoặc nhấn `Delete`/`Backspace` khi slider có focus, hệ thống SHALL đặt tham số về `default` theo loại nguồn (`defaultRgb` với ảnh không RAW) bằng một patch có History. | FR-031, US-023, TT-07 |
| REQ-U03-07 | Event | WHEN slider có focus và người dùng nhấn `←/→` hoặc `↓/↑`, hệ thống SHALL đổi giá trị ±1 `step`; với `Shift` ±10 `step`; `PageUp/PageDown` ±10 `step`; `Home/End` về `min/max`; mỗi lần nhấn hoặc chuỗi nhấn liên tục cách nhau < 600 ms SHALL gộp thành 1 bước History. | FR-032, 02_DESIGN CMP-01 |
| REQ-U03-08 | Event | WHEN người dùng bấm vào giá trị số (hoặc `Enter` khi slider có focus), hệ thống SHALL mở ô nhập số chấp nhận dấu thập phân `,` và `.`, dấu `−`/`-`/`+`; `Enter` xác nhận, `Esc` hủy, `Tab` xác nhận và chuyển focus. | FR-032, CMP-02 |
| REQ-U03-09 | Unwanted | IF giá trị nhập ngoài `[min, max]` THEN hệ thống SHALL kẹp về biên gần nhất, áp giá trị đã kẹp và hiện thông báo nhẹ (`aria-live="polite"`, không dialog) `edit.control.clamped`; IF chuỗi không phân tích được THEN SHALL giữ giá trị cũ, đánh dấu ô lỗi và không gửi patch. | FR-032, Constitution 12.1 |
| REQ-U03-10 | State | WHILE con trỏ ở trên slider mà slider không có focus và không giữ `Alt`, cuộn chuột SHALL cuộn panel (không đổi giá trị); WHILE slider có focus hoặc đang giữ `Alt`, mỗi nấc cuộn SHALL đổi ±1 `step` (Shift ±10). | FR-032 |
| REQ-U03-11 | State | WHILE tham số khác `default`, control SHALL hiển thị chấm "đã chỉnh" (kèm hình dạng, không chỉ màu) cạnh nhãn; slider hai chiều (min < 0 < max) SHALL có vạch tại `neutral`; Nhiệt độ/Sắc độ/Hue SHALL có nền track gradient mô tả hướng kéo. | CMP-01, 02_DESIGN §4 |
| REQ-U03-12 | Ubiquitous | Nhiệt độ màu SHALL hiển thị bằng K và ánh xạ vị trí núm theo thang **mired** đã định nghĩa ở P05 (vùng 2000–12000 K chiếm ~80 % hành trình), bước 50 K; mọi số SHALL định dạng bằng `Intl` theo locale (vi `0,35`; en `0.35`); đơn vị khoa học (EV, K, %, °, px) không dịch. | P05 §6, FR-159, REQ-F05-19 |
| REQ-U03-13 | Event | WHEN người dùng bấm "Đặt lại" của một panel/nhóm, hệ thống SHALL gọi `dev_reset_params{scope:'section'}` cho đúng các section của nhóm (1 bước History); WHEN chọn "Đặt lại tất cả", hệ thống SHALL hỏi xác nhận (`common.dialog.confirm_reset`) rồi gọi `scope:'all'`, có thể hoàn tác. | FR-031, FR-155, REQ-P02-08 |
| REQ-U03-14 | Event | WHEN một khung preview `final` mới hiển thị, hệ thống SHALL cập nhật histogram (R, G, B, Luma — 256 bin từ khung nhị phân `HISTOGRAM` của `dev_get_histogram`) ≤ 50 ms sau khung đó và SHALL nhận histogram ≤ 10 Hz khi đang kéo. | FR-027, US-021, F04 binary-frames §2 |
| REQ-U03-15 | Ubiquitous | Histogram SHALL có hai chỉ báo cháy sáng/mất tối (tam giác, sáng khi > 0 pixel chạm 0 hoặc 255 ở kênh bất kỳ của khung hiển thị); bấm chỉ báo hoặc phím `J` SHALL bật/tắt overlay cảnh báo của U04; trạng thái SHALL đọc được bằng trình đọc màn hình. | FR-027, view.clipping.warning |
| REQ-U03-16 | Event | WHEN người dùng kéo ngang trong một trong 5 vùng histogram (Đen, Tối, Phơi sáng, Sáng, Trắng), hệ thống SHALL đổi tương ứng `tone.blacks`, `tone.shadows`, `exposure.ev`, `tone.highlights`, `tone.whites` như slider của chính tham số đó (cùng throttle/coalesce), và tô sáng vùng đang trỏ khi hover. | 02_DESIGN CMP-03 |
| REQ-U03-17 | Event | WHEN con trỏ di chuyển trên ảnh ở module Chỉnh sửa, hệ thống SHALL hiển thị giá trị R, G, B (0–255 hoặc %) tại điểm đó dưới histogram qua `dev_get_pixel_info`, tối đa 20 lời gọi/s, và ẩn khi con trỏ rời ảnh. | IMP-UI-010 |
| REQ-U03-18 | Ubiquitous | Curve editor SHALL: vẽ trên vùng vuông 256×256 đơn vị (co giãn theo panel), trục 0–255 hiển thị, lưu [0,1]; thêm điểm bằng click, xóa bằng nhấp đúp điểm hoặc kéo ra ngoài khung; tối đa 16 điểm/kênh; chọn kênh RGB/R/G/B; hiển thị histogram kênh làm nền; vẽ đường cong bằng mảng 257 mẫu từ `curve_sample` của P06 (không tự nội suy). | FR-034, FR-036, REQ-P06-12, CMP-04 |
| REQ-U03-19 | State | WHILE khóa đơn điệu bật (mặc định), kéo một điểm SHALL không cho vượt hoành độ của điểm kề và không làm đường cong nghịch biến; WHEN người dùng tắt khóa, editor SHALL cho phép đường cong đảo. | P06 §6, FR-034 |
| REQ-U03-20 | Ubiquitous | Curve editor SHALL điều khiển được bằng bàn phím: `Tab`/`Shift+Tab` chuyển điểm, mũi tên di chuyển 1/255 (Shift ×10), `Insert`/`+` thêm điểm giữa điểm đang chọn và điểm kế, `Delete` xóa điểm (trừ hai đầu mút); mỗi điểm SHALL có `aria-valuetext` "vào X, ra Y" theo locale. | NFR-051, NFR-054, P06 §6 |
| REQ-U03-21 | Ubiquitous | Bánh xe màu SHALL hiển thị 3 vùng (Tối, Giữa, Sáng) và Global; kéo chấm SHALL đổi Hue (góc) và Saturation (bán kính) trong một patch; thanh Luminance riêng; ô số H (0–360°), S, L; `Shift` khi kéo khóa Hue (chỉ đổi Saturation); nhấp đúp tâm đặt lại bánh xe; slider Blending và Balance dựng từ catalog. | FR-042, FR-043, FR-044, CMP-05, P07 §6 |
| REQ-U03-22 | Ubiquitous | Bánh xe màu SHALL điều khiển được bằng bàn phím: `←/→` Hue ±1°, `↑/↓` Saturation ±1, Shift ×10, `Alt+↑/↓` Luminance ±1; vai trò ARIA `group` gồm 3 `slider` (H, S, L) có nhãn i18n. | NFR-051, NFR-054, P07 §6 |
| REQ-U03-23 | Event | WHEN người dùng chọn eyedropper WB và bấm lên ảnh, hệ thống SHALL gọi `dev_pick_wb(x,y)` với tọa độ chuẩn hóa từ `CanvasToolHost` (U04) và áp `{temp_k, tint}` bằng 1 patch; IF điểm bị cháy/không trung tính THEN SHALL hiện toast `edit.wb.picker_out_of_range` và không đổi tham số; `Esc` SHALL thoát công cụ. | FR-021, US-014, P05 §6 |
| REQ-U03-24 | Event | WHEN người dùng kéo dọc trên ảnh với công cụ TAT HSL đang bật (kênh H/S/L đang chọn), hệ thống SHALL lấy `dev_color_sample` tại điểm bắt đầu, tính patch bằng `hsl_tat_patch` cho từng delta và gửi như kéo slider (1 bước History/lần kéo, `coalesceKey "tat"`). | FR-038, US-034, REQ-P07-10, REQ-P07-11 |
| REQ-U03-25 | Event | WHEN người dùng bấm Tự động (`edit.basic.auto`), hệ thống SHALL gọi `dev_auto_tone`, áp patch trả về bằng `dev_set_params{label:'auto'}` thành đúng 1 bước History, và hiển thị chấm "đã chỉnh" trên các slider bị đổi. | FR-026, US-018, REQ-P05-19 |
| REQ-U03-26 | Event | WHEN người dùng thả tệp `.cube` hoặc ảnh Hald vào panel Hồ sơ/LUT hoặc chọn "Nhập LUT", hệ thống SHALL gọi lệnh nhập của P08 và chọn LUT vừa nhập; IF tệp không hợp lệ THEN SHALL hiển thị lỗi qua `common.error.lut_invalid`/`common.error.hald_invalid` (DEC-011) và giữ LUT cũ. | FR-047, FR-048, US-044, P08 §6 |
| REQ-U03-27 | Event | WHEN công cụ Crop được bật, hệ thống SHALL vẽ khung crop, tay nắm 8 hướng, lưới 1/3 qua `CanvasToolHost` (U04) và cập nhật `geometry.crop`/`angle` theo tỉ lệ đã khóa (FR-057) bằng patch khi thả chuột; công cụ đường thẳng (straighten) SHALL tính góc từ đoạn kéo với sai số ≤ 0,1°. | FR-057, FR-058, US-027, IMP-UI-009 |
| REQ-U03-28 | Ubiquitous | Mọi control Develop (kể cả nút đặt lại, chọn kênh, công cụ trên ảnh, chỉ báo histogram) SHALL có `ToolKey` 4 trường (DEC-007) gắn qua `use:help`/`HelpTip`; slider SHALL truyền `slider{defaultValue, format}` cho tooltip (TT-07); control bị khóa (ví dụ AI denoise khi thiếu model, Quang học khi không có profile) SHALL có `disabledReasonKey` (TT-06). | Constitution 6.1, FR-164, FR-165, REQ-F05-11, REQ-F05-17 |
| REQ-U03-29 | Ubiquitous | Mọi control SHALL dùng được bằng bàn phím với thứ tự focus theo thứ tự hiển thị, có `role` và `aria-valuemin/max/now/valuetext` (slider) hoặc `aria-checked` (toggle) và `aria-label` từ i18n; focus ring 2 px; tương phản chữ ≥ 4,5:1, thành phần UI ≥ 3:1; trạng thái "đã chỉnh" và cảnh báo không truyền đạt chỉ bằng màu. | NFR-051, NFR-052, NFR-054, Constitution 11 |
| REQ-U03-30 | State | WHILE đang kéo slider, curve hay bánh xe, hệ thống SHALL ẩn tooltip (TT-05), phóng to nhãn giá trị và không chặn thao tác bởi banner/toast mới. | TT-05, 02_DESIGN §4 Dragging |
| REQ-U03-31 | Event | WHEN `dev://params-changed` đến từ nguồn khác (undo/redo, preset, auto, sync) hoặc người dùng chuyển ảnh, hệ thống SHALL cập nhật mọi control hiển thị theo params mới trong ≤ 1 khung hình (≤ 16 ms p95 với ~120 control, chế độ `advanced`) mà không phát patch ngược. | REQ-F04-07, FR-151 |
| REQ-U03-32 | Ubiquitous | Ở cửa sổ 1366×768, DPI 100–200 %, cỡ chữ 100–150 % và pseudo-locale +40 %, nhãn control SHALL không bị cắt ngoài quy tắc ellipsis có tooltip; hàng slider cao 28 px CSS ở 100 %; panel cuộn dọc khi tràn. | NFR-026, NFR-053, NFR-058 |
| REQ-U03-33 | Optional | WHERE R06/F05 phát cảnh báo thuộc module Chỉnh sửa (`common.warning.highlights_clipped`, `shadows_clipped`, `preset_strong`), panel phải SHALL hiển thị banner CMP-11 (không chặn, có "Tại sao?" mở guide, "Bỏ qua") tối đa 1 banner cùng lúc. | UX-006, 02_DESIGN CMP-11, SPEC-R06 §6 |
| REQ-U03-34 | Unwanted | IF `dev_set_params` trả `E_INVALID_ARG` hoặc session đóng giữa lúc kéo THEN control SHALL quay về giá trị của `dev_get_params` mới nhất, hiển thị lỗi qua `messageKey` (DEC-011) tối đa 1 lần/lần kéo và không treo luồng UI. | REQ-P02-07, REQ-F04-16, Constitution 12.1 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U03-01** (REQ-U03-01, -02, -03) — Given catalog thật (`dev_param_catalog('raw')`) và manifest Develop, When chạy test phủ, Then mọi path có `i18n ≠ null` thuộc section Develop có đúng 1 control, 0 path thừa/trùng, mỗi control có `minLevel = tier`; xóa 1 path khỏi manifest → test fail chỉ rõ path; grep mã `ui/src/lib/develop/**` không có hằng số min/max/step của tham số (lint `literaw/no-param-literal`).
  - Kiểm chứng: TC-UNIT-DEVUI-001, TC-UNIT-DEVUI-002
- **AC-U03-02** (REQ-U03-01) — Given `ParamMeta` `/exposure/ev` (min −5, max 5, step 0.01, default 0, unit EV, i18n `edit.basic.exposure`), When factory dựng control, Then là `Slider` hai chiều có vạch tại 0, `aria-valuemin=-5`, `aria-valuemax=5`, nhãn = `t("edit.basic.exposure.label")`; `ParamMeta` kind `enum` 3 tùy chọn → `Segmented`; kind `bool` → `Toggle`; kind `points` → `CurveEditor`.
  - Kiểm chứng: TC-UNIT-DEVUI-003
- **AC-U03-03** (REQ-U03-04, -05) — Given mock IPC ghi thời điểm, When mô phỏng kéo 2 s với 240 sự kiện pointermove ở 120 Hz, Then số lời gọi `dev_set_params` ≤ số animation frame (≈ 120), lời gọi cuối mang giá trị cuối, mọi lời gọi cùng `coalesceKey`; input→IPC p95 ≤ 4 ms và 0 long task > 50 ms (PerformanceObserver).
  - Kiểm chứng: TC-UNIT-UI-002, TC-UNIT-DEVUI-004, TC-PERF-DEVUI-001
- **AC-U03-04** (REQ-U03-05) — Given ảnh 24MP fit-screen trên máy Tier B (và Tier A, Tier C), When script kéo slider Phơi sáng 10 s, Then độ trễ input → frame present (timestamp `gen`) p95 ≤ 33 ms (Tier B), ≤ 16 ms (Tier A), ≤ 60 ms (Tier C); phần UI (input→IPC + nhận→present) p95 ≤ 10 ms.
  - Kiểm chứng: TC-PERF-DEVUI-002, TC-PERF-PIPE-002
- **AC-U03-05** (REQ-U03-06, -11) — Given Phơi sáng +1,25 (chấm "đã chỉnh" hiện), When nhấp đúp vào núm, Then giá trị = 0, chấm biến mất, History có thêm 1 bước "Đặt lại Phơi sáng"; Given ảnh JPEG và tham số có `defaultRgb` khác `default`, When nhấp đúp, Then về `defaultRgb`; `Delete` khi focus cho cùng kết quả.
  - Kiểm chứng: TC-UNIT-UI-001, TC-UNIT-DEVUI-005
- **AC-U03-06** (REQ-U03-07) — Given slider Vùng tối (step 1) có focus ở 0, When nhấn `→` 3 lần (cách 100 ms), `Shift+→` 1 lần, `End`, Then giá trị lần lượt 1, 2, 3, 13, 100 và History tăng đúng 1 bước cho chuỗi `→` và 1 bước cho mỗi phím còn lại (`Shift+→` cách > 600 ms).
  - Kiểm chứng: TC-UNIT-UI-001, TC-UNIT-DEVUI-006
- **AC-U03-07** (REQ-U03-08, -09) — Given locale vi và slider Phơi sáng, When gõ "0,35" Enter, Then 0.35 áp dụng và hiển thị "0,35"; gõ "0.35" cũng được; gõ "7" Enter → kẹp 5, thông báo `edit.control.clamped` qua `aria-live`; gõ "abc" → ô lỗi, không patch; `Esc` khôi phục giá trị cũ; locale en hiển thị "0.35".
  - Kiểm chứng: TC-UNIT-DEVUI-007
- **AC-U03-08** (REQ-U03-10) — Given panel Cơ bản cuộn được và con trỏ ở trên slider chưa focus, When cuộn 3 nấc, Then panel cuộn, giá trị không đổi; When slider có focus (hoặc giữ Alt) và cuộn 3 nấc lên, Then +3 `step`, 1 bước History.
  - Kiểm chứng: TC-UNIT-DEVUI-008
- **AC-U03-09** (REQ-U03-12) — Given catalog Nhiệt độ [2000, 50000] K, When núm ở 80 % hành trình, Then giá trị ≈ 12000 K (± 1 bước); mỗi vị trí ánh xạ hai chiều ổn định (pos→K→pos sai ≤ 1 px); giá trị hiển thị "5.500 K" (vi) / "5,500 K" (en).
  - Kiểm chứng: TC-UNIT-DEVUI-009
- **AC-U03-10** (REQ-U03-13) — Given đã chỉnh 4 tham số tone và 2 tham số HSL, When bấm "Đặt lại" panel Cơ bản, Then chỉ section `tone`, `exposure`, `presence`, `wb` (theo manifest) về default, HSL giữ nguyên, 1 bước History; When "Đặt lại tất cả" → dialog xác nhận; Hủy → không đổi; Đồng ý → `save()` = `{}`, `Ctrl+Z` khôi phục.
  - Kiểm chứng: TC-UNIT-DEVUI-010, TC-E2E-DEVUI-001
- **AC-U03-11** (REQ-U03-14, -15) — Given khung `final` gen 42 và mock Channel gửi histogram 4×256, When khung hiển thị, Then canvas histogram vẽ xong ≤ 50 ms; khi đang kéo ≤ 10 lần/s; Given 1 pixel 255 ở kênh R, Then tam giác cháy sáng sáng và `aria-label` đọc "Có vùng cháy sáng"; bấm tam giác hoặc `J` → U04 nhận `toggleClipping()`.
  - Kiểm chứng: TC-UNIT-DEVUI-011, TC-UNIT-HIST-001
- **AC-U03-12** (REQ-U03-16, -17) — Given histogram, When hover 5 vùng, Then vùng đúng được tô và tooltip ghi tên tham số; When kéo ngang +40 px trong vùng "Vùng tối", Then `tone.shadows` tăng như kéo slider cùng tỉ lệ, 1 bước History; Given con trỏ trên ảnh, Then readout R/G/B cập nhật ≤ 20 lần/s và biến mất khi rời ảnh.
  - Kiểm chứng: TC-UNIT-DEVUI-012, TC-E2E-DEVUI-002
- **AC-U03-13** (REQ-U03-18, -19) — Given kênh R có 2 điểm đầu mút, When click 14 lần ở vị trí khác nhau, Then có 16 điểm; click lần thứ 15 không thêm và hiện gợi ý `edit.curve.max_points`; nhấp đúp 1 điểm giữa → còn 15; Given khóa đơn điệu bật, When kéo điểm 3 vượt hoành độ điểm 4, Then bị chặn tại điểm 4 − 1/255; đường vẽ trùng mẫu `curve_sample` (sai ≤ 0,5 px CSS).
  - Kiểm chứng: TC-UNIT-DEVUI-013, TC-UNIT-CRV-001
- **AC-U03-14** (REQ-U03-20) — Given curve có 4 điểm và chỉ dùng bàn phím, When `Tab` tới điểm 2, `↑` ×5, `Shift+→`, `Delete` ở điểm 3, Then điểm 2 tăng 5/255, dịch 10/255, điểm 3 bị xóa, điểm đầu mút không xóa được; NVDA đọc "Điểm 2: vào 64, ra 69" (vi) / "Point 2: in 64, out 69" (en).
  - Kiểm chứng: TC-UNIT-DEVUI-014, TC-E2E-DEVUI-003
- **AC-U03-15** (REQ-U03-21, -22) — Given bánh xe Tối, When kéo chấm tới góc 210°, bán kính 40 %, Then 1 patch `grading.shadows {h:210, s:40}`; kéo với Shift giữ h = 210 khi đổi bán kính; nhấp đúp tâm → `{h:0,s:0,l:0}`; bàn phím `→` ×5, `↑` ×3, `Alt+↑` → h 215, s 43, l +1; trình đọc màn hình thấy 3 slider có nhãn.
  - Kiểm chứng: TC-UNIT-DEVUI-015, TC-E2E-DEVUI-003
- **AC-U03-16** (REQ-U03-23, -24) — Given ảnh G3 (P07) và eyedropper bật, When click vùng xám, Then `dev_pick_wb` nhận tọa độ chuẩn hóa đúng (±1 px ảnh so với điểm click ở zoom fit và 100 %) và 1 patch WB; click vùng cháy → toast `edit.wb.picker_out_of_range`, params không đổi; `Esc` thoát. Given TAT kênh S, When kéo lên 20 đơn vị trên má, Then patch từ `hsl_tat_patch` được gửi, History +1.
  - Kiểm chứng: TC-UNIT-DEVUI-016, TC-E2E-DEVUI-004
- **AC-U03-17** (REQ-U03-25, -26) — Given ảnh mở, When bấm Tự động, Then đúng 1 bước History nhãn auto, các slider đổi có chấm "đã chỉnh", `Ctrl+Z` trả về trạng thái trước; When thả `film.cube` hợp lệ, Then LUT xuất hiện và được chọn; thả `.cube` hỏng → thông điệp `common.error.lut_invalid`, LUT cũ giữ nguyên.
  - Kiểm chứng: TC-UNIT-DEVUI-017, TC-E2E-DEVUI-005
- **AC-U03-18** (REQ-U03-27) — Given tỉ lệ 4:5 khóa, When kéo góc khung crop, Then tỉ lệ giữ 4:5 (±1 px ảnh), patch gửi khi thả chuột (1 bước History); When kéo đường thẳng theo đường chân trời nghiêng 3,2° trong ảnh lưới, Then `angle` = −3,2° ± 0,1°.
  - Kiểm chứng: TC-UNIT-DEVUI-018, TC-E2E-DEVUI-006
- **AC-U03-19** (REQ-U03-28, -29) — Given build UI, When chạy `literaw/require-help-key`, `i18n-check` và axe-core trên module Chỉnh sửa ở 3 chế độ × vi/en, Then 100 % control có `ToolKey` 4 trường hợp lệ, slider có `aria-value*`, 0 vi phạm serious/critical, mọi control đạt được bằng `Tab` theo thứ tự hiển thị; control AI denoise khi thiếu model có tooltip lý do khóa.
  - Kiểm chứng: TC-UNIT-DEVUI-019, TC-E2E-003, TC-E2E-021
- **AC-U03-20** (REQ-U03-30) — Given tooltip đang chờ (300 ms hover), When pointerdown kéo slider, Then không tooltip nào hiện trong suốt lần kéo; nhãn giá trị phóng to; toast mới trong lúc kéo không lấy focus.
  - Kiểm chứng: TC-UNIT-DEVUI-020, TC-UNIT-TIP-008
- **AC-U03-21** (REQ-U03-31) — Given chế độ `advanced` (~120 control) và mock event `dev://params-changed{source:'undo'}`, When params đổi 30 trường, Then mọi control cập nhật trong 1 rAF (≤ 16 ms p95, 100 lần), 0 lời gọi `dev_set_params` phát ra.
  - Kiểm chứng: TC-UNIT-DEVUI-021, TC-PERF-DEVUI-003
- **AC-U03-22** (REQ-U03-32) — Given 1366×768 × DPI 100/150/200 % × cỡ chữ 100/150 % × vi/en/vi-XA, When chụp panel phải ở `advanced`, Then script phát hiện tràn báo 0 lỗi ngoài nhãn có ellipsis + tooltip.
  - Kiểm chứng: TC-E2E-DEVUI-007, TC-E2E-014
- **AC-U03-23** (REQ-U03-33) — Given R06/F05 phát cảnh báo `highlights_clipped` rồi `preset_strong`, When hiển thị, Then panel phải chỉ có 1 banner (mới nhất), "Tại sao?" phát `help:open-guide` với anchor của cảnh báo, "Bỏ qua" ẩn cảnh báo đó trong phiên.
  - Kiểm chứng: TC-UNIT-DEVUI-022
- **AC-U03-24** (REQ-U03-34) — Given mock IPC trả `E_INVALID_ARG` cho lời gọi thứ 3 trong lúc kéo, When kéo tiếp, Then control quay về giá trị của `dev_get_params`, 1 toast lỗi (không phải 1 toast/lời gọi), luồng UI không có long task > 50 ms.
  - Kiểm chứng: TC-UNIT-DEVUI-023

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Slider → frame present (end-to-end) | p95 ≤ 33 ms Tier B; ≤ 16 ms Tier A; ≤ 60 ms Tier C (DEC-023) | timestamp input → `gen` hiển thị (Windows, tauri-driver) | TC-PERF-DEVUI-002 |
| Phần UI: input → IPC rời luồng UI | p95 ≤ 4 ms | `performance.now()` + mock IPC | TC-PERF-DEVUI-001 |
| Phần UI: khung nhận → present | p95 ≤ 6 ms | `requestVideoFrameCallback`/rAF mark | TC-PERF-DEVUI-002 |
| Long task trong khi kéo | 0 task > 50 ms | PerformanceObserver `longtask` | TC-PERF-DEVUI-001 |
| Lời gọi `dev_set_params` khi kéo | ≤ 1/animation frame | đếm mock IPC | TC-UNIT-UI-002 |
| Cập nhật toàn bộ control sau undo/đổi ảnh | ≤ 16 ms p95 (~120 control) | Vitest browser bench | TC-PERF-DEVUI-003 |
| Mount module Chỉnh sửa (lần đầu, `advanced`) | ≤ 150 ms p95 Tier B | Playwright trace | TC-PERF-DEVUI-004 |
| Histogram sau khung `final` | ≤ 50 ms; ≤ 10 Hz khi kéo | timestamp khung → vẽ xong | TC-UNIT-DEVUI-011 |
| RAM UI module Develop | ≤ 40 MB heap JS tăng thêm | DevTools heap snapshot | TC-PERF-DEVUI-004 |
| Độ chính xác màu | Không áp dụng (UI không biến đổi pixel; đường curve vẽ từ mẫu engine sai ≤ 0,5 px) | so mẫu `curve_sample` | TC-UNIT-DEVUI-013 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key tham số** (4 trường) do P05–P10 sở hữu và cung cấp nội dung: `edit.basic.*`, `edit.curve.*`, `edit.hsl.*`, `edit.grading.*`, `edit.profile.*`, `edit.detail.*`, `edit.optics.*`, `edit.crop.*` (danh sách hiện có 159 tool-leaf + key chờ của P02 `path-to-node.md` §3). Spec này **không** viết nội dung cho các key đó.
- **Tool-leaf mới** (4 trường, DEC-007/DEC-010) cho control không phải tham số: `edit.panel.reset` (đặt lại nhóm), `edit.panel.reset_all`, `edit.control.numeric_entry`, `edit.histogram.clip_highlights`, `edit.histogram.clip_shadows`, `edit.histogram.readout`, `edit.histogram.drag_regions`, `edit.curve.channel_rgb`, `edit.curve.channel_r`, `edit.curve.channel_g`, `edit.curve.channel_b`, `edit.curve.add_point`, `edit.grading.wheel_reset`, `edit.wb.picker` (P05 đề xuất, dùng chung), `edit.hsl.tat` (P07), `edit.crop.tool`, `edit.crop.grid_overlay`, `edit.detail.view_100`.
- **Chuỗi thường mới:** `edit.control.clamped` (ICU: `{value}`, `{min}`, `{max}`), `edit.control.invalid_number`, `edit.curve.max_points`, `edit.curve.point_valuetext` (ICU `{i}`, `{x}`, `{y}`), `edit.histogram.has_clipped_highlights`, `edit.histogram.has_clipped_shadows`, `edit.histogram.region.{blacks,shadows,exposure,highlights,whites}`, `edit.grading.axis.{hue,saturation,luminance}`.
- **Dùng lại:** `common.button.reset`, `common.dialog.confirm_reset.*`, `common.tooltip.double_click_reset`, `common.warning.*`, `view.histogram.main`, `view.clipping.warning`, `common.error.*` (DEC-011).
- **Hướng dẫn:** anchor có sẵn `03-chinh-sua-co-ban#{can-bang-trang,tong,profile-va-lut,chi-tiet-quang-hoc,crop}`, `04-mau-sac-hsl-color-grading#{duong-cong,hsl,color-grading}`; anchor đề xuất `03-chinh-sua-co-ban#thao-tac-thanh-truot` (kéo, nhấp đúp, nhập số, phím) và `03-chinh-sua-co-ban#histogram` (đề xuất — Content).
- **Phím tắt** (đăng ký qua `ShortcutRegistry` U01, phạm vi `edit`): `J` cảnh báo cháy/tối, `Ctrl+U` Tự động, `W` eyedropper WB (đề xuất, Q-U03-03), `R` công cụ Crop (đề xuất — xung đột `R` Xóa AI chỉ ở phạm vi `retouch`), `Esc` thoát công cụ trên ảnh.
- **A11y:** REQ-U03-20/-22/-29; control trên canvas (crop, TAT, eyedropper) có tương đương bàn phím: crop dùng ô số x/y/w/h + góc; TAT có tương đương là slider HSL; eyedropper có preset WB + slider.
- **Văn phong:** thông báo kẹp giá trị trung tính, không đổ lỗi ("Đã đặt về 5,00 — giới hạn của Phơi sáng").
- **Rào chắn thẩm mỹ:** không thêm giới hạn mới; chỉ hiển thị cảnh báo do R06 cung cấp (REQ-U03-33).

## 7. Dữ liệu & hợp đồng
- `contracts/devui_types.ts` — `ControlKind`, `ControlDescriptor`, `ControlFactory`, `SliderModel` (thang hiển thị, `toPos/fromPos`), `PanelManifest`, `CanvasTool` (giao diện tiêu thụ `CanvasToolHost` của U04), `HistogramData`, `NumericParse`.
- `contracts/control-mapping.md` — bảng `ParamMeta` → control, luật thang (linear/mired/percent/angle), luật bước, luật định dạng, ma trận tương tác (chuột/bàn phím/cuộn/chạm), luật History/coalesce.
- `contracts/panel-manifest.develop.json` — manifest panel Develop (panel id khớp `contracts/panel-registry.md` của U01).
- IPC dùng (không thêm command mới): `dev_param_catalog`, `dev_get_params`, `dev_set_params{coalesceKey,label}`, `dev_reset_params`, `dev_auto_tone`, `dev_pick_wb`, `dev_get_pixel_info`, `dev_get_histogram` (Channel `kind=1`), `curve_sample` (P06), `dev_color_sample`, `hsl_tat_patch` (P07), lệnh nhập/xóa LUT (P08), `geom_rotate` và crop (P10); event `dev://params-changed`, `dev://preview-frame` (DEC-028), `dev://render-state`.
- Không đổi sidecar/schema tham số (P02/P13 sở hữu).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** P02 (`dev_param_catalog` T-P02-06; coalesce History P13), P05 (`dev_auto_tone`, `dev_pick_wb`, thang mired), P06 (`curve_sample`), P07 (`dev_color_sample`, `hsl_tat_patch`), P08 (nhập LUT), P09 (tham số Detail), P10 (`geom_*`, fit_crop), U01 (`PanelRegistry`, `ShortcutRegistry`), U04 (`CanvasToolHost`, overlay cháy sáng, zoom 100 %), F04/F05. Tiêu thụ: M01 (slider cục bộ), R0x, L03, L01 (thanh Mức độ) dùng lại `Slider`.
- **Rủi ro:** độ trễ NFR-004 phụ thuộc chủ yếu core (P02/P11) và đường đưa khung (F02, RISK-002); UI chỉ có ngân sách ~10 ms — đo sớm ở T-U03-02 với mock IPC.
- **Rủi ro:** catalog chưa đủ key (danh sách chờ P02 §3; key parametric P06, wheel P07) → test phủ ở chế độ cảnh báo tới khi P05–P10 xong i18n (Q-U03-01).
- **Rủi ro:** Svelte 5 cập nhật ~120 control mỗi khung khi undo → dùng store theo path (`$state` granular, không tạo lại object params) và `$derived` theo control.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-U03-01 — Key i18n chưa tồn tại cho path đã có trong catalog (P06 `param_*`, P07 `wheel_hue/sat/lum` — P02 để `i18n=null`, P09 `denoise_luma_detail`, P10 `perspective_*`). Đề xuất: test phủ (REQ-U03-02) ở mức cảnh báo tới khi P05–P10 Done, sau đó lỗi; trục bánh xe dùng `edit.grading.axis.*` (chuỗi thường) thay vì tool-leaf riêng. — UX Lead + Content — S3
- [ ] Q-U03-02 — Nhấp đúp đặt lại về `default` (FR-031, REQ-P02-21) hay `neutral` (P05 §6 "về neutral")? Khác nhau ở tham số có default ≠ neutral (WB as-shot, sharpen amount). Spec chọn `default` theo loại nguồn; đề xuất DEC. — UX Lead + Imaging Lead — S3
- [ ] Q-U03-03 — Phím tắt mới trong phạm vi `edit`: `W` (eyedropper WB), `R` (Crop, giống Lightroom) — `R` đã dùng cho "Xóa AI" ở phạm vi `retouch` (01_UX §6). Hợp lệ theo REQ-U01-10 vì khác phạm vi; UX xác nhận. — UX Lead — S3
- [ ] Q-U03-04 — Cuộn chuột đổi giá trị (FR-032) dễ đổi nhầm khi cuộn panel; spec chỉ cho đổi khi slider có focus hoặc giữ Alt (REQ-U03-10). Cần xác nhận với beta tester. — UX Lead — S3
- [ ] Q-U03-05 — Vị trí guide của tham số P06/P09/P10 đề xuất `04-mau-sac-nang-cao#duong-cong`, `06-chi-tiet#…`, `07-ong-kinh-va-cat#…` không khớp mục lục thật (`04-mau-sac-hsl-color-grading`, `06-retouch-da`, `07-tao-dang-…`). Đề xuất dùng anchor hiện có trong `03-chinh-sua-co-ban` và `04-mau-sac-hsl-color-grading`; U05 lint sẽ chặn anchor gãy. — Content + spec owner P06/P09/P10 — S3
- [ ] Q-U03-06 — Loupe 1:1 nhúng trong panel Chi tiết (P09 §6) cần viewport thứ hai từ core (`dev_set_viewport` chưa hỗ trợ nhiều viewport). Spec thay bằng nút "Xem 100 %" (`edit.detail.view_100`) gọi zoom 100 % của U04; loupe nhúng hoãn v1.x. — PM + Tech Lead — S3
- [ ] Q-U03-07 — Giữ `Alt` khi kéo Masking (P09) để xem mặt nạ cần cờ hiển thị chẩn đoán phía core (chưa có trong P09 IPC). Đề xuất bổ sung `dev_set_view_debug{sessionId, mode:'sharpen_mask'|null}` qua contract F04 — Tech Lead xác nhận chủ sở hữu (P09 hay U04). — Tech Lead — S4
- [ ] Q-U03-08 — Histogram: FR-027 yêu cầu ngưỡng "≥ 99 %/≤ 1 %" còn spec dùng 0/255 của khung hiển thị 8-bit; cần thống nhất định nghĩa "cháy" (giá trị hiển thị hay scene-linear trước DRT). — Imaging Lead + QA — S3
- [ ] Q-U03-09 — Lint `literaw/no-param-literal` (cấm hằng min/max/step trong mã Develop) là rule ESLint mới ngoài F05; xác nhận đặt trong `tools/eslint-plugin-literaw` (F05 sở hữu plugin). — Frontend Lead — S3
