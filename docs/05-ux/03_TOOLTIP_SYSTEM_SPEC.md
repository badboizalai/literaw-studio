# 03 — Đặc tả Hệ thống Tooltip 3 cấp

- **Mục đích**: Mọi tool đều giải thích chi tiết khi rê chuột, giúp người mới dùng ngay mà không cần học trước.
- **Phạm vi**: Toàn bộ slider, nút, icon, mục menu, thẻ preset.
- **Chủ sở hữu**: UX Lead (nội dung) + Frontend (component `HelpTip`).
- **Trạng thái**: Draft
- **Liên kết**: [02_DESIGN_SYSTEM](02_DESIGN_SYSTEM.md), [04_TOOLTIP_CONTENT_CATALOG](04_TOOLTIP_CONTENT_CATALOG.md), [06_USER_GUIDE_STRUCTURE](06_USER_GUIDE_STRUCTURE.md)

## 1. Ba cấp trợ giúp
| Cấp | Kích hoạt | Nội dung | Giới hạn |
|---|---|---|---|
| **1. Tooltip ngắn** | Rê chuột dừng **400 ms** | `tooltip_short`: 1 câu, nói công cụ làm gì + hiệu quả kéo lên/xuống | ≤ **80 ký tự**; kèm phím tắt nếu có |
| **2. Tooltip dài (rich)** | Giữ chuột thêm **1,2 s**, hoặc bấm **Shift**, hoặc bấm icon **?**, hoặc F1 khi đang focus | `tooltip_long`: Là gì → Khi nào dùng → Giá trị thường dùng → Lưu ý; **ô GIF/ảnh Trước-Sau mini** (240×150); phím tắt; nút "Xem hướng dẫn" | ≤ 600 ký tự văn bản; ảnh ≤ 80 KB |
| **3. Liên kết hướng dẫn** | Bấm "Xem hướng dẫn" trong tooltip dài | Mở Sổ hướng dẫn tại `guide_anchor` | Deep link `file#anchor` |

## 2. Quy tắc hành vi
| ID | Quy tắc |
|---|---|
| TT-01 | Tooltip ngắn xuất hiện sau 400 ms (cấu hình 0–1500 ms), biến mất ngay khi chuột rời hoặc bắt đầu kéo slider. |
| TT-02 | Khi đã hiện 1 tooltip, di chuyển sang control kề bên: hiện tức thì (0 ms) trong vòng 600 ms ("warm-up") để dễ quét. |
| TT-03 | Tooltip dài đứng yên khi chuột di chuyển vào chính nó (vùng cầu nối 8px) để người dùng bấm link/copy. Esc đóng. |
| TT-04 | Chỉ một tooltip tại một thời điểm. |
| TT-05 | Không hiện khi đang kéo/vẽ (cọ, slider) hoặc khi menu đang mở. |
| TT-06 | Control bị vô hiệu hóa vẫn có tooltip, giải thích **vì sao bị khóa** (ví dụ: "Cần có khuôn mặt trong ảnh"). |
| TT-07 | Tooltip ghi giá trị mặc định và "Nhấp đúp để đặt lại" với slider. |
| TT-08 | Tooltip dài hiển thị thêm "Ví dụ trước/sau" nếu có GIF (nhẹ, lazy-load, lặp 2 lần rồi dừng). |
| TT-09 | Cảm ứng/bút: nhấn giữ 500 ms = tooltip ngắn; chạm icon ? = tooltip dài. |
| TT-10 | Có thể **tắt hoàn toàn** hoặc chỉ tắt tooltip ngắn trong Cài đặt > Gợi ý khi di chuột (tùy chọn: Bật / Chỉ khi nhấn Shift / Tắt). Tắt thì icon ? và F1 vẫn dùng được. |
| TT-11 | Tooltip lấy chuỗi qua i18n; đổi ngôn ngữ cập nhật tức thì kể cả khi đang hiển thị. |

## 3. Vị trí & hình thức
- Mặc định đặt **bên trái** control khi nằm ở panel phải (không che ảnh quá nhiều), ngược lại bên phải; fallback trên/dưới; tự lật khi sát mép cửa sổ (collision-aware, dùng Floating UI).
- Mũi tên nhỏ trỏ vào control, khoảng cách 8px. Chiều rộng tooltip ngắn tối đa 280px, dài 360px.
- Nền `--bg-elevated`, chữ `--text-primary`, phím tắt hiện dạng `kbd`.
- Cấu trúc tooltip dài:
```
┌────────────────────────────────────┐
│ Vùng sáng                    [ ? ] │
│ Kéo xuống để lấy lại chi tiết ... │
│ ▸ Khi nào dùng: ...                │
│ ▸ Thường dùng: −20 đến −80         │
│ ▸ Lưu ý: ...                       │
│ ┌──────────────┐  Phím tắt: ...    │
│ │ GIF trước/sau│                   │
│ └──────────────┘                   │
│ Xem hướng dẫn →                    │
└────────────────────────────────────┘
```

## 4. Hỗ trợ bàn phím & a11y
- Khi control nhận **focus** bằng bàn phím: tooltip ngắn hiện sau 400 ms; nhấn **Shift+F1** hoặc **F1** mở tooltip dài; Esc đóng; Enter trên "Xem hướng dẫn" mở guide.
- Liên kết bằng `aria-describedby` tới tooltip; nội dung dài có thể đọc bằng screen reader qua nút "Giải thích".
- Không dùng tooltip làm cách duy nhất để hiểu nhãn: nhãn phải đủ rõ.

## 5. Schema khóa i18n
```
<module>.<tool>.<field>.{label, tooltip_short, tooltip_long, guide_anchor}
```
- `module` ∈ `view | edit | retouch | effects | preset | context | library | batch | export | common`.
- `tool`: nhóm/công cụ (vd `basic`, `hsl`, `skin`, `liquify`), `field`: thanh/tùy chọn (vd `exposure`). Ví dụ: `edit.basic.exposure.label`.
- `guide_anchor` có dạng `<tên-file-guide>#<anchor>`, ví dụ `03-chinh-sua-co-ban#can-bang-trang`. Mở `guide/<locale>/<tên-file>.md` tại heading có `{#anchor}`.
- Mỗi key có đủ **4** trường; không được thiếu ở bất kỳ locale nào (CI kiểm tra).
- Tooltip dài lưu ở dạng văn bản đơn giản (hỗ trợ **in đậm** và xuống dòng `\n`); biến nội suy `{name}`.
- Tooltip long trong catalog được ghép từ: *Là gì → Khi nào dùng → Giá trị thường dùng → Lưu ý*.
- File: `locales/vi.json`, `locales/en.json`; thêm `zh.json` sau mà không đổi code.
- Chuỗi chung (menu, nút, hộp thoại, lỗi) nằm dưới `common.*`.

### Kiểm tra tự động (CI)
1. Hai locale có cùng tập key (script so sánh).
2. `tooltip_short` ≤ 80 ký tự.
3. `guide_anchor` tồn tại trong file guide tương ứng.
4. Mọi control trong UI có `data-help-key` tồn tại trong locale (lint).
5. Không có chuỗi tiếng Việt cứng trong mã nguồn.

## 6. Hướng dẫn viết nội dung (tiếng Việt)
1. **Thân thiện, như người bạn chỉ nghề**: "Kéo sang phải để...", không dùng văn phong sách giáo khoa.
2. **Không thuật ngữ khi không cần**; nếu bắt buộc, giải thích bằng ví dụ: "Tương phản = khoảng cách giữa sáng và tối".
3. **Đưa con số**: luôn có khoảng giá trị thường dùng ("thường +0,3 đến +0,7"). Giá trị lấy từ research là *điểm xuất phát*.
4. **Nói hậu quả của việc kéo lên/xuống** ("kéo lên = sáng hơn").
5. **Câu ngắn**, một ý một câu; chủ động; tối đa 80 ký tự ở bản ngắn.
6. **Cảnh báo sai lầm hay gặp** (Lưu ý): da nhựa, cháy sáng, ám màu.
7. **Nhất quán thuật ngữ**: Phơi sáng, Vùng sáng, Vùng tối, Điểm trắng, Điểm đen, Độ rõ, Khử mù, Độ rực, Bão hòa; thuật ngữ gốc trong ngoặc ở lần đầu: "Sắc độ (Tint)".
8. **Không đổ lỗi, không ra lệnh cứng**: "Bạn có thể thử...".
9. **Trung lập về thẩm mỹ**: nói "tone Hàn thường...", không nói "đẹp/xấu".
10. **Tên riêng và phím tắt giữ nguyên**: `Ctrl+Z`.
11. **Bản EN**: ngắn gọn, văn phong hướng dẫn; dùng thuật ngữ chuẩn của Lightroom (Exposure, Highlights...) để người chuyển từ Lightroom nhận ra.
12. **Mẫu**: *Là gì → Khi nào dùng → Giá trị thường dùng → Lưu ý*.
Ví dụ tốt: "Kéo xuống để lấy lại chi tiết ở vùng sáng như trời, áo trắng." (68 ký tự).
Ví dụ xấu: "Điều chỉnh biên độ của phân bố chói ở nửa trên histogram."

## 7. Component & dữ liệu
- Component Svelte `<HelpTip key="edit.basic.exposure">...</HelpTip>`; hoặc action `use:help={'edit.basic.exposure'}`.
- Dữ liệu tải lazy theo module; GIF nằm ở `assets/help/<key>.webp` (tùy chọn, ≤ 80 KB).
- Phân tích (opt-in): đếm tooltip dài/guide link được mở để ưu tiên viết lại nội dung.

## 8. Tiêu chí nghiệm thu
| ID | Tiêu chí |
|---|---|
| AC-TT-01 | 100% control có `data-help-key` |
| AC-TT-02 | Đúng thời gian 400 ms ± 50 ms (test E2E) |
| AC-TT-03 | Tooltip lật vị trí khi sát mép |
| AC-TT-04 | Đổi ngôn ngữ cập nhật tooltip đang mở |
| AC-TT-05 | Tắt tooltip trong Cài đặt có hiệu lực ngay |
