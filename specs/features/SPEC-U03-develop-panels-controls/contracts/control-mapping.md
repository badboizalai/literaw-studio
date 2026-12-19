# Ánh xạ `ParamMeta` → control & ma trận tương tác — SPEC-U03

| Mục | Nội dung |
|---|---|
| Mục đích | Luật duy nhất để `ControlFactory` dựng control từ danh mục tham số (`dev_param_catalog`, REQ-P02-21) và hành vi chuẩn của control |
| Trạng thái | Approved (CHG-0022) — UX Lead xác nhận §3–§5 ở T-U03-16 |
| Liên quan | `devui_types.ts`, `panel-manifest.develop.json`, SPEC-P02 `params.d.ts` (`ParamMeta`), 02_DESIGN_SYSTEM CMP-01…05 |

## 1. Chọn loại control
| `ParamMeta.kind` | Điều kiện | Control | Ghi chú |
|---|---|---|---|
| `float` / `int` | có `min`, `max` | `Slider` (+ `NumericField`) | hai chiều nếu `min < neutral < max` → vạch giữa tại `neutral` |
| `float` / `int` | thiếu `min`/`max` | lỗi build (`coverage.ts`) | P02 AC-P02-01 bắt buộc có range |
| `bool` | — | `Toggle` (`role="switch"`) | |
| `enum` | ≤ 4 tùy chọn | `Segmented` (`radiogroup`) | nhãn tùy chọn: `<i18n>.option.<value>` (chuỗi thường) |
| `enum` 2 giá trị | manifest `widget:"toggle"` | `Toggle` | giá trị đầu = tắt, thứ hai = bật (vd. `/denoise/mode` classic↔ai, Q-P09-07) |
| `enum` | > 4 tùy chọn | `Select` (tìm nhanh khi > 12, CMP-14) | |
| `points` | path `/curve/*` | `CurveEditor` | chỉ khi manifest `widget:"curve"` |
| `string` | id tài nguyên (profile, LUT) | `ResourcePicker` | danh sách từ IPC của P04/P08 |
| nhóm `{h,s,l}` | manifest `widget:"wheel"` | `ColorWheel` | 3 path lá gom thành 1 control; tooltip dùng key nhóm |
| `array` | — | không dựng (thuộc spec khác) | phải nằm trong `ownedElsewhere` |

## 2. Thang hiển thị (`scale`)
| scale | pos ∈ [0,1] → value | Hiển thị | Dùng cho |
|---|---|---|---|
| `linear` (mặc định) | `min + pos·(max−min)` | `Intl.NumberFormat` theo số chữ số thập phân của `step` | đa số |
| `mired` | theo P05 plan §2.5: p ∈ [0; 0,8] ↦ μ tuyến tính 500→83,33 (2000–12000 K), p ∈ [0,8; 1] ↦ μ 83,33→20 (12000–50000 K); T = 10⁶/μ làm tròn 50 K | số nguyên + " K" | `/wb/temp_k` (manifest `scale:"mired"`; hàm thuần `scales.ts`, không cần trường mới trong catalog P02) |
| `percent` | linear | số + " %" (vi có khoảng trắng hẹp theo `Intl`) | 0–100 / 0–200 |
| `angle` | linear | số + "°" | `/geometry/crop/angle`, hue |
Làm tròn: `round((v − min)/step)·step + min`, rồi kẹp. Bất biến: `fromPos(toPos(v)) == v` với mọi v trên lưới `step` (duyệt toàn bộ lưới, TC-UNIT-DEVUI-009 — không thêm dependency property-test).

## 3. Ma trận tương tác Slider (CMP-01)
| Thao tác | Kết quả | History |
|---|---|---|
| Kéo núm/track | đổi giá trị liên tục; Shift = chậm ×0,1 | 1 bước/lần kéo (`coalesceKey = path#dragId`) |
| Click track (không kéo) | nhảy tới vị trí | 1 bước |
| Nhấp đúp núm/track/nhãn | về `default` (`defaultRgb` cho ảnh không RAW) | 1 bước "Đặt lại …" |
| `←/↓`, `→/↑` | ±1 step | gộp chuỗi < 600 ms |
| `Shift` + mũi tên, `PageUp/PageDown` | ±10 step | như trên |
| `Home/End` | min/max | 1 bước |
| `Delete`/`Backspace` | về default | 1 bước |
| `Enter` hoặc click giá trị | mở `NumericField` | — |
| Kéo ngang trên nhãn (scrub) | như kéo núm, độ nhạy 1 step/2 px CSS | 1 bước/lần kéo |
| Cuộn chuột | chỉ khi focus hoặc giữ `Alt`: ±1 step (Shift ±10) | gộp < 600 ms |
| Chạm/bút | nhấn giữ 500 ms = tooltip (TT-09); kéo như chuột | như chuột |

## 4. NumericField (CMP-02)
- Chấp nhận: `^\s*[+\-−]?\d+([.,]\d+)?\s*$`; `−` (U+2212) = `-`; phân cách hàng nghìn **không** chấp nhận khi gõ (tránh nhầm `1.234` vi/en).
- `Enter`/`Tab`/blur = xác nhận; `Esc` = hủy; ngoài khoảng → kẹp + `edit.control.clamped`; không phân tích được → trạng thái lỗi, không patch.
- Hiển thị lại theo locale (`Intl`), số chữ số thập phân = số chữ số của `step`.

## 5. CurveEditor & ColorWheel
| Thao tác | CurveEditor | ColorWheel |
|---|---|---|
| Click | thêm điểm (≤ 16/kênh) | đặt chấm tại vị trí |
| Kéo | di chuyển điểm (khóa đơn điệu mặc định) | đổi h (góc) + s (bán kính); Shift khóa h |
| Nhấp đúp | xóa điểm (trừ đầu mút); nền = đặt lại kênh | tâm = đặt lại {h,s,l} |
| Bàn phím | `Tab` chọn điểm; mũi tên ±1/255 (Shift ×10); `+`/`Insert` thêm; `Delete` xóa | `←/→` h ±1°, `↑/↓` s ±1, `Alt+↑/↓` l ±1, Shift ×10 |
| ARIA | `group` + mỗi điểm `slider` (`aria-valuetext` = `edit.curve.point_valuetext`) | `group` + 3 `slider` H/S/L |
Quy ước góc bánh xe: `h` là hue HSV sRGB như P07 REQ-P07-13 (`dir(h)`, 0° = đỏ); hiển thị 0° ở hướng 3 giờ, tăng ngược chiều kim đồng hồ (quyết định U03, CHG-0022); số 0–360°.

## 6. Luật History & đồng bộ
- Mọi thay đổi do người dùng → `dev_set_params{patch, coalesceKey?, label?}`; core gộp theo `coalesceKey` (P13).
- Đặt lại panel/nhóm → 1 `dev_set_params{patch:{<section>:null,…}, label:'reset'}` (RFC 7396); "Đặt lại tất cả" → `dev_reset_params{scope:'all'}` sau xác nhận.
- Sự kiện `dev://params-changed{source}` (`ChangeSource` F04: `ui|undo|redo|preset|auto|snapshot|reset`): `ui` với version ≤ version đã gửi → bỏ qua; nguồn khác → áp toàn bộ.
- Lỗi `E_INVALID_ARG` → `dev_get_params` rồi gán lại; 1 toast/`dragId`.

## 7. Định dạng số
`Intl.NumberFormat(locale, {minimumFractionDigits: d, maximumFractionDigits: d})`, `d = max(0, −floor(log10(step)))`; dấu trừ hiển thị `−` (U+2212); đơn vị không dịch: `EV`, `K`, `%`, `°`, `px`.
