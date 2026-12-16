# PanelRegistry — luật chế độ & phân bổ panel (SPEC-U01)

| Mục | Nội dung |
|---|---|
| Mục đích | Một nguồn duy nhất quyết định panel nào hiện ở chế độ nào; luật đếm "≤ 8 control" (FR-030) |
| Trạng thái | Draft — bảng §2 là **đề xuất** từ `01_UX_PRINCIPLES_IA.md` §2–§3, UX Lead duyệt (Q-U01-03) |
| Liên quan | `shell_types.ts` (`PanelDescriptor`), SPEC-U03 (panel Develop), R0x, L0x, P12 |

## 1. Luật hiển thị
1. Thứ tự chế độ: `oneclick (0) < basic (1) < advanced (2)`. Panel hiển thị khi `minLevel ≤ level`.
2. Module **Thư viện** không dùng chế độ: mọi panel `minLevel = oneclick` (01_UX §3 "Mọi chế độ giống nhau"); segmented control chế độ ẩn ở Thư viện.
3. Đổi chế độ chỉ đổi tập hiển thị: không gọi command tham số, không đổi lựa chọn công cụ đang dùng; nếu công cụ đang hoạt động (vd. cọ mask) bị ẩn → công cụ được bỏ chọn (không xóa dữ liệu mask).
4. Trong 1 panel có thể có control con với `minLevel` riêng (vd. panel Tông ở `basic` hiện 4 thanh, ở `advanced` thêm "phương pháp"); control con khai báo qua cùng cơ chế (`PanelDescriptor` lồng hoặc thuộc tính `data-min-level`).
5. "Chỉnh sửa ẩn": panel bị ẩn có ít nhất một path trong `paramPaths` xuất hiện trong params sparse (P02: trường có mặt = khác mặc định) → góp 1 nhóm vào số đếm; `revealLevel` = `minLevel` của panel.

## 2. Phân bổ đề xuất (module Chỉnh sửa / Retouch / Hiệu ứng / Xuất)
| Panel (id) | Module | Vùng | minLevel | Ghi chú |
|---|---|---|---|---|
| `edit.oneclick` (Tự động + Mức độ + Retouch nhanh) | edit | right | oneclick | chỉ hiện ở `oneclick` (`maxLevel = oneclick`); ở `basic`/`advanced` nút Tự động nằm trong panel Cơ bản |
| `preset.browser` (Preset & Ngữ cảnh) | edit | left | oneclick | danh sách preset = 1 control |
| `edit.basic` (WB, Phơi sáng, Tông) | edit | right | basic | |
| `edit.color` (Vibrance/Saturation, HSL rút gọn) | edit | right | basic | HSL đầy đủ ở `edit.hsl` |
| `edit.crop` | edit | right | basic | |
| `edit.profile` (Hồ sơ màu/LUT) | edit | right | basic | |
| `edit.curve` | edit | right | advanced | |
| `edit.hsl` | edit | right | advanced | |
| `edit.grading` | edit | right | advanced | |
| `edit.detail` | edit | right | advanced | |
| `edit.optics` | edit | right | advanced | |
| `edit.mask` | edit | right | advanced | mask nâng cao (01_UX §2) |
| `history.panel`, `snapshot.panel` | edit | left | basic | Lịch sử/Snapshot |
| `retouch.quick` | retouch | right | oneclick | Retouch nhanh (Tự nhiên) |
| `retouch.skin` (Làm mịn), `retouch.heal` (Che khuyết điểm) | retouch | right | basic | |
| `retouch.dodge_burn`, `retouch.liquify`, `retouch.body` | retouch | right | advanced | |
| `effects.presets` | effects | right | oneclick | |
| `effects.*` (từng thanh) | effects | right | advanced | 01_UX §3 |
| `export.presets` (Web/In) | export | right | basic | |
| `export.full` (tùy chọn đầy đủ) | export | right | advanced | P12 |

Bổ sung vào `PanelDescriptor` (khi hiện thực): trường tùy chọn `maxLevel` cho panel chỉ dành cho `oneclick`.

## 3. Luật đếm control `oneclick` (REQ-U01-06)
Đếm trong **panel phải + panel trái** của module Chỉnh sửa ở chế độ `oneclick`:
- Mỗi control tương tác thay đổi trạng thái ảnh = 1 (nút Tự động, thanh Mức độ, nút Retouch nhanh, chọn Ngữ cảnh…).
- Danh sách preset (lưới thẻ) = 1 control (chọn 1 phần tử).
- **Không đếm**: tab module, segmented control chế độ, Trước/Sau, zoom, nút đóng/thu gọn panel, nút trợ giúp `?`, Hoàn tác/Làm lại (thuộc shell, không thuộc panel).
- Kiểm bằng `PanelRegistry.oneclickControlCount("edit") ≤ 8` trong test CI (TC-UNIT-SHELL-003).

Ước tính hiện tại: Ngữ cảnh (1) + Preset (1) + Mức độ (1) + Tự động (1) + Retouch nhanh (1) + Giữ da tự nhiên (1) = 6 ≤ 8.
