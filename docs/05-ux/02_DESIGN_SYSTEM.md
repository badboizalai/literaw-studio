# 02 — Design System

- **Mục đích**: Định nghĩa token, component, trạng thái và tiêu chuẩn tiếp cận để UI nhất quán, đẹp và không làm lệch cảm nhận màu.
- **Phạm vi**: Frontend Svelte 5 (Tauri v2). Token xuất ra CSS variables.
- **Chủ sở hữu**: UX Lead + Frontend/UX Engineer.
- **Trạng thái**: Draft
- **Liên kết**: [01_UX_PRINCIPLES_IA](01_UX_PRINCIPLES_IA.md), [03_TOOLTIP_SYSTEM_SPEC](03_TOOLTIP_SYSTEM_SPEC.md)

## 1. Triết lý
- **Nền xám trung tính 18%** (xấp xỉ L* ≈ 50 sRGB #777 cho vùng canvas bao quanh ảnh; vùng panel tối hơn #232323) để UI không làm lệch cảm nhận màu và độ sáng của ảnh. Không dùng nền đen tuyệt đối, không dùng nền màu.
- UI **vô sắc (achromatic)**; chỉ một màu nhấn (accent) dùng tiết kiệm. Màu bão hòa chỉ dành cho ảnh và cảnh báo.
- Đẹp theo hướng tối giản, tương phản vừa đủ, bo góc nhỏ; hợp thẩm mỹ châu Á: gọn, thoáng, ít trang trí.
- Hỗ trợ giao diện sáng (tùy chọn) nhưng **mặc định tối**; khi chỉnh màu nên dùng chế độ "Tập trung" (canvas xám trung tính, ẩn viền).

## 2. Token
### 2.1 Màu (CSS variables)
| Token | Giá trị | Dùng cho |
|---|---|---|
| `--bg-canvas` | #777777 (xám ~18% phản xạ, trung tính) | Nền quanh ảnh khi Tập trung |
| `--bg-canvas-dark` | #2B2B2B | Nền quanh ảnh mặc định |
| `--bg-app` | #1E1E1E | Nền cửa sổ |
| `--bg-panel` | #252525 | Panel |
| `--bg-elevated` | #2F2F2F | Menu, tooltip |
| `--bg-hover` | #383838 | Hover |
| `--border` | #3A3A3A | Viền |
| `--text-primary` | #E6E6E6 | Chữ chính (tương phản 11:1 trên panel) |
| `--text-secondary` | #A8A8A8 | Chữ phụ (6:1) |
| `--text-disabled` | #6B6B6B | Vô hiệu |
| `--accent` | #4DA3FF | Nhấn (focus, slider đang kéo) |
| `--accent-hover` | #6BB3FF | |
| `--success` | #4CC38A | Thành công |
| `--warning` | #E8B04A | Cảnh báo/guardrail |
| `--danger` | #E5604D | Lỗi |
| `--clip-highlight` | #FF3B30 | Overlay cháy sáng |
| `--clip-shadow` | #2F7BFF | Overlay mất tối |
| `--mask-overlay` | rgba(255,59,59,0.45) | Mask |
Chế độ sáng (tùy chọn): `--bg-app #D8D8D8`, `--bg-panel #E8E8E8`, `--text-primary #1A1A1A`.

### 2.2 Khoảng cách (4px grid)
`--sp-1 4px, --sp-2 8px, --sp-3 12px, --sp-4 16px, --sp-5 24px, --sp-6 32px`. Chiều cao hàng slider 28px; panel padding 12px.

### 2.3 Bo góc & bóng
`--r-sm 3px, --r-md 6px, --r-lg 10px`. Bóng tooltip: `0 4px 16px rgba(0,0,0,.45)`.

### 2.4 Typography
- Font chính: **Be Vietnam Pro** (hỗ trợ đầy đủ dấu tiếng Việt) hoặc **Inter** (có Vietnamese subset); fallback `Segoe UI, system-ui, sans-serif`. Số: `font-variant-numeric: tabular-nums`.
- Bản đóng gói: nhúng font woff2 subset Latin + Vietnamese (≈ 60–90 KB mỗi weight) để chạy offline.
- Thang chữ:
| Token | Size/line | Dùng |
|---|---|---|
| `--fs-xs` | 11/16 | Chú thích, phím tắt |
| `--fs-sm` | 12/18 | Nhãn slider, giá trị |
| `--fs-md` | 13/20 | Nội dung panel (mặc định) |
| `--fs-lg` | 15/22 | Tiêu đề nhóm |
| `--fs-xl` | 18/26 | Tiêu đề dialog |
| `--fs-2xl` | 24/32 | Onboarding, guide H1 |
- Kiểm thử chữ có dấu chồng ("Ữ", "Ặ", "Ể") không bị cắt: line-height tối thiểu 1.4; quy tắc test pseudo-locale.

### 2.5 Chuyển động
`--t-fast 90ms`, `--t-med 160ms`, `--t-slow 260ms`; easing `cubic-bezier(.2,.8,.2,1)`. Tôn trọng "Giảm chuyển động" của hệ điều hành.

## 3. Component
| ID | Component | Mô tả & hành vi |
|---|---|---|
| CMP-01 | **Slider** | Nhãn trái, giá trị phải, track; **nhấp đúp = reset** (tooltip nhắc "Nhấp đúp để đặt lại"); Shift = chậm; Ctrl = bước nhỏ; phím mũi tên ±1, Shift+mũi tên ±10; vạch giữa với slider hai chiều; chấm sáng khi khác mặc định; nền track hiển thị gradient hữu ích (Nhiệt độ: xanh→vàng) |
| CMP-02 | **Ô nhập số** | Gõ số, kéo ngang trên nhãn để thay đổi, Enter xác nhận, Esc hủy, hỗ trợ dấu phẩy thập phân VN (",") và chấm |
| CMP-03 | **Histogram** | RGB + Luma, hover hiển thị vùng tương ứng trên ảnh, nhấp vào vùng sẽ điều chỉnh kiểu "kéo trực tiếp"; cảnh báo cháy/tối |
| CMP-04 | **Đường cong** | Canvas 256×256; thêm điểm bằng click, xóa bằng nhấp đúp; Tab chuyển điểm; kênh RGB/R/G/B; hiển thị histogram nền; nút Nâng điểm đen |
| CMP-05 | **Bánh xe màu** | 3 bánh (Tối/Giữa/Sáng) + Global; kéo chấm đổi Sắc/Đậm; thanh Luminance; nhập số H/S |
| CMP-06 | **Overlay mask** | Phủ đỏ (45%), chế độ trắng-đen, viền; nút Hiện/Ẩn (O); pin mask trên ảnh; danh sách mask kèm icon mắt |
| CMP-07 | **Trước/Sau chia đôi** | Thanh kéo ngang/dọc; bấm giữ `\`; nhãn "Gốc"/"Đã chỉnh" |
| CMP-08 | **Thẻ preset (Preset card)** | Ảnh thumbnail áp preset, tên, thanh **Mức độ 0–200%** hiện khi chọn, nhãn ngữ cảnh, ✓ "Giữ da tự nhiên" |
| CMP-09 | **Tooltip** | 3 tầng (xem 03) |
| CMP-10 | **Toast** | Góc dưới phải, 3s, hoàn tác được; tối đa 3 toast |
| CMP-11 | **Banner cảnh báo guardrail** | Dải vàng ở đầu panel: biểu tượng, câu ngắn, nút "Sửa nhanh", "Bỏ qua", "Tại sao?" (mở guide) |
| CMP-12 | **Nút** | Primary (accent), Secondary (viền), Ghost, Danger; icon-only có aria-label |
| CMP-13 | **Công tắc / Checkbox / Radio** | Kích thước hit-area ≥ 32px |
| CMP-14 | **Dropdown / Menu** | Tìm nhanh khi > 12 mục |
| CMP-15 | **Tab chế độ (Một chạm/Cơ bản/Chuyên sâu)** | Segmented control cố định trên panel |
| CMP-16 | **Filmstrip & thumbnail** | Sao, cờ, nhãn màu, trạng thái đã chỉnh |
| CMP-17 | **Thanh tiến trình & hủy** | Cho AI/Xuất |
| CMP-18 | **Dialog** | Tiêu đề, nội dung, nút (phải-trái: Primary rồi Hủy), Esc đóng |
| CMP-19 | **Coach mark** | Bong bóng chỉ vào control + bước x/y (xem 05) |
| CMP-20 | **Empty state** | Icon, tiêu đề, mô tả, 1 hành động chính |
| CMP-21 | **Cọ (brush cursor)** | Vòng tròn size, vòng trong hardness; hiển thị flow |
| CMP-22 | **Thanh trạng thái** | Zoom, GPU, bộ nhớ, tiến trình |

## 4. Trạng thái
| Trạng thái | Quy tắc |
|---|---|
| Default | Màu chữ `--text-primary` |
| Hover | Nền `--bg-hover`, kích hoạt tooltip ngắn sau 400ms |
| Focus (bàn phím) | Viền 2px `--accent` cách 2px; luôn thấy rõ |
| Active/Pressed | Tối hơn 8% |
| Dragging (slider) | Giá trị phóng to, tooltip ẩn |
| Modified | Chấm accent cạnh nhãn; nhấp đúp nhãn reset |
| Disabled | `--text-disabled`, tooltip giải thích **vì sao** bị khóa |
| Loading | Skeleton hoặc spinner < 1s; thanh tiến trình > 1s |
| Error | Viền `--danger` + thông điệp hướng dẫn cách sửa |
| Warning (guardrail) | Banner vàng, không chặn thao tác |

## 5. Tiếp cận (a11y)
- Tương phản chữ ≥ 4.5:1 (WCAG AA), thành phần UI ≥ 3:1.
- Toàn bộ thao tác bằng bàn phím; thứ tự Tab hợp lý; phím tắt không xung đột với IME tiếng Việt (Telex/VNI) — **không dùng phím chữ đơn trong ô nhập**.
- ARIA: slider `role="slider"` với `aria-valuenow/min/max`, `aria-label` từ i18n; tooltip `role="tooltip"` + `aria-describedby`.
- Không truyền đạt thông tin chỉ bằng màu (cháy sáng có cả họa tiết sọc).
- Tôn trọng cỡ chữ hệ điều hành (UI scale 100–200%), DPI cao.
- Hỗ trợ Giảm chuyển động.
- Hỗ trợ IME: Telex/VNI không bị bắt phím tắt khi đang gõ.

## 6. Kiểm thử thiết kế
- Storybook cho component; ảnh chụp snapshot (Playwright) cho vi/en.
- Axe-core kiểm a11y; pseudo-locale (+40% độ dài) kiểm vỡ layout.
- Hiệu chuẩn: kiểm tra trên màn hình sRGB phổ thông (không chỉ màn chuẩn) vì người dùng VN thường dùng laptop panel kém.
