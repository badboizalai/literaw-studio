# 01 — Nguyên tắc UX & Kiến trúc thông tin (IA)

- **Mục đích**: Chốt triết lý UX, cấu trúc module, danh sách màn hình, wireframe, phím tắt và luồng điều hướng của LiteRAW Studio.
- **Phạm vi**: UI desktop Windows (Tauri v2 + Svelte 5), tiếng Việt mặc định, chuyển English tức thì.
- **Chủ sở hữu**: UX Lead (phối hợp Frontend/UX Engineer, Product/BA).
- **Trạng thái**: Draft
- **Liên kết**: [PROJECT_BRIEF](../PROJECT_BRIEF.md), [02_DESIGN_SYSTEM](02_DESIGN_SYSTEM.md), [03_TOOLTIP_SYSTEM_SPEC](03_TOOLTIP_SYSTEM_SPEC.md), [05_ONBOARDING](05_ONBOARDING.md), `../06-research/01_LIGHTROOM_CAMERARAW_TOOLS.md`, `../06-research/07_TREND_VIETNAM.md`

## 1. Yêu cầu cốt lõi từ chủ sản phẩm
App phải **DỄ DÙNG**: (1) mọi công cụ có giải thích chi tiết khi rê chuột; (2) có **sổ hướng dẫn** tích hợp; (3) UI tiếng Việt, đổi English dễ dàng, không restart.

| ID | Yêu cầu UX | Tiêu chí nghiệm thu |
|---|---|---|
| UX-001 | Mọi slider/công cụ có tooltip 3 tầng | 100% key trong catalog có `tooltip_short`, `tooltip_long`, `guide_anchor`; kiểm tra tự động trong CI |
| UX-002 | 3 chế độ One-click / Cơ bản / Chuyên sâu | Chuyển chế độ không mất chỉnh sửa; người mới hoàn thành chỉnh ảnh đầu tiên < 3 phút |
| UX-003 | Đổi ngôn ngữ tức thì | Không restart; mọi chuỗi qua i18n; không còn chuỗi cứng (lint) |
| UX-004 | Non-destructive | Ảnh gốc không bao giờ bị ghi; mọi thao tác hoàn tác được |
| UX-005 | Trước/Sau luôn 1 phím | Phím `\` hoạt động ở mọi module |
| UX-006 | Guardrail chống quá tay | Cảnh báo khi da quá mịn, cháy sáng, preset > 130%, liquify mạnh |
| UX-007 | Sổ hướng dẫn tìm kiếm được, offline | Tìm < 200 ms; deep link từ tooltip tới đúng mục |

## 2. Nguyên tắc thiết kế
1. **Tiết lộ dần (progressive disclosure)** — ba tầng:
   - **Một chạm (One-click)**: nút Tự động, chọn preset theo ngữ cảnh, 1 thanh Mức độ, nút Retouch nhanh (Tự nhiên). Dành cho người mới, ảnh số lượng lớn.
   - **Cơ bản**: Cân bằng trắng, Phơi sáng, Tông, Màu, Preset, Làm mịn da, Crop. 5–8 thanh cho 90% ảnh.
   - **Chuyên sâu**: đường cong, HSL/Point Color, color grading, mask nâng cao, quang học, liquify tay.
   Chế độ chỉ ẩn/hiện control; **giá trị đã chỉnh vẫn áp dụng** khi bị ẩn (có chấm báo "đang có chỉnh sửa ẩn").
2. **Mặc định an toàn (safe defaults)**: mọi hiệu ứng retouch mặc định ở mức Tự nhiên (30–50); preset mặc định 80%; Giữ da tự nhiên bật 60%.
3. **Trước/Sau mọi lúc**: chia đôi, cạnh nhau, nhấn giữ `\`. Vị trí lưu theo ảnh.
4. **Non-destructive**: sidecar `.literaw.json`; lịch sử chỉnh sửa; Snapshot; hoàn tác vô hạn trong phiên.
5. **Nói tiếng của nhiếp ảnh gia Việt**: "Vùng sáng", "Vùng tối", "Da trắng ấm" thay vì thuật ngữ khó; thuật ngữ gốc ở tooltip dài hoặc trong ngoặc ("Sắc độ (Tint)").
6. **Đẹp theo ngữ cảnh**: chọn Ngữ cảnh chụp (cưới, kỷ yếu, beauty, street...) để preset, mức làm mịn, tỉ lệ crop gợi ý khác nhau (xem 06-research/07).
7. **Phản hồi tức thì**: preview < 100 ms cho slider; tác vụ nặng (AI) có thanh tiến trình và hủy được.
8. **Học ngay trong lúc dùng**: tooltip → Sổ hướng dẫn → công thức từng bước (recipe).
9. **Nhẹ nhàng, ít gây rối**: nền xám trung tính, không viền thừa; chỉ một màu nhấn.
10. **Khả năng tiếp cận**: dùng được bằng bàn phím; tương phản đạt WCAG AA; xem 02.

## 3. Kiến trúc thông tin — 5 module
| # | Module (vi / en) | Chức năng chính | Chế độ nào hiển thị gì |
|---|---|---|---|
| 1 | **Thư viện / Library** | Nhập ảnh, duyệt lưới, chấm sao, cờ, nhãn màu, lọc, so sánh, chọn ảnh | Mọi chế độ giống nhau |
| 2 | **Chỉnh sửa / Edit** | Profile, WB, Tông, Đường cong, HSL, Color grading, Chi tiết, Quang học, Crop, Mask | Một chạm: Auto + Preset; Cơ bản: Basic + Màu; Chuyên sâu: tất cả |
| 3 | **Retouch** | Xóa/sửa (Heal, Clone, AI), Da, Mắt-răng-môi, Liquify, Dáng người | Một chạm: Retouch nhanh; Cơ bản: Làm mịn + Che khuyết điểm; Chuyên sâu: D&B, tay |
| 4 | **Hiệu ứng / Effects** | Hạt phim, Vignette, Glow, Halation, Tia sáng, Light leak, Lens blur | Một chạm: preset hiệu ứng; Chuyên sâu: từng thanh |
| 5 | **Xuất / Export** | Preset xuất, Hàng loạt, Watermark, Metadata | Cơ bản: preset Web/In; Chuyên sâu: tùy chọn đầy đủ |

Thanh bên trái: Preset & Ngữ cảnh, Lịch sử, Snapshot. Thanh bên phải: các bảng của module hiện tại. Thanh dưới: filmstrip.

## 4. Danh sách màn hình / dialog
| ID | Màn hình | Ghi chú |
|---|---|---|
| SCR-01 | Chào mừng & Onboarding | Xem [05_ONBOARDING](05_ONBOARDING.md) |
| SCR-02 | Thư viện – lưới | Thumbnail, bộ lọc |
| SCR-03 | Thư viện – So sánh/Khảo sát | 2–4 ảnh |
| SCR-04 | Chỉnh sửa (màn hình chính) | Wireframe mục 5 |
| SCR-05 | Retouch | Overlay mặt, mask da |
| SCR-06 | Hiệu ứng | Bảng thanh trượt |
| SCR-07 | Xuất & Hàng loạt | Hàng đợi, tiến trình |
| SCR-08 | Sổ hướng dẫn | Bảng bên + tìm kiếm |
| SCR-09 | Cài đặt | Ngôn ngữ, tooltip, GPU, bộ nhớ đệm, bản quyền |
| SCR-10 | Quản lý Preset | Nhập .xmp, .cube, thư mục |
| SCR-11 | Phím tắt | Bảng tra |
| DLG-01 | Xác nhận đặt lại/xóa | |
| DLG-02 | Báo lỗi / báo cáo crash | Tùy chọn |
| DLG-03 | Cập nhật & License | Tùy chọn |

## 5. Wireframe
### 5.1 Màn hình Chỉnh sửa (chính)
```
┌──────────────────────────────────────────────────────────────────────────────┐
│ Tệp Sửa Xem Công cụ Preset Trợ giúp   [Thư viện|Chỉnh sửa|Retouch|Hiệu ứng|Xuất]  VI|EN  ? │
├───────────┬──────────────────────────────────────────────────┬───────────────┤
│ PRESET &  │  [Một chạm | Cơ bản | Chuyên sâu]   Trước|Sau  Z │ Histogram     │
│ NGỮ CẢNH  │                                                  │ ───────────── │
│ ▸ Ngữ cảnh│                                                  │ ▾ Hồ sơ màu   │
│   Cưới    │             ẢNH (canvas GPU)                     │ ▾ Cân bằng    │
│ ▸ Tone kem│                                                  │   trắng       │
│ ▸ Tone Hàn│                                                  │   Nhiệt độ ──●│
│ ▸ Film    │                                                  │   Sắc độ  ──●│
│   Mức độ  │                                                  │ ▾ Tông        │
│   ──●─ 80%│                                                  │   Phơi sáng ─●│
│ LỊCH SỬ   │                                                  │   Tương phản─●│
│ SNAPSHOT  │                                                  │ ▸ Màu  ▸ Chi  │
│           │                                                  │   tiết ▸ Mask │
├───────────┴──────────────────────────────────────────────────┴───────────────┤
│ ▢▢▢▢▢▢▢▢▢  filmstrip (sao / cờ)                    100% │ GPU: OK │ 212 MB    │
└──────────────────────────────────────────────────────────────────────────────┘
```
### 5.2 Màn hình Thư viện
```
┌ Thư viện ────────────────────────────────────────────────────────────────────┐
│ [Nhập ảnh] [Lọc: ★≥3 ⚑ ● ISO]  Tìm...             Lưới | So sánh | Khảo sát  │
├────────────┬─────────────────────────────────────────────┬──────────────────┤
│ Thư mục    │ ▢ ▢ ▢ ▢ ▢ ▢                                 │ Thông tin ảnh    │
│ Bộ sưu tập │ ▢ ▢ ▢ ▢ ▢ ▢   (★ ⚑ nhãn màu trên mỗi ô)     │ EXIF, sao, nhãn  │
│ Gần đây    │                                             │ [Chỉnh sửa →]    │
└────────────┴─────────────────────────────────────────────┴──────────────────┘
```
### 5.3 Màn hình Retouch
```
┌ Retouch ─────────────────────────────────────────────────────────────────────┐
│ Công cụ: [Chấm sửa][Clone][Xóa AI][Cọ D&B][Liquify]      Trước|Sau          │
├──────┬───────────────────────────────────────────┬───────────────────────────┤
│ Cọ   │  ẢNH + overlay mặt (điểm mốc) + mask da   │ ▾ Da: Chế độ [Tự nhiên]   │
│ Size │                                           │   Mức độ  ──●─ 40         │
│ Mềm  │                                           │   Giữ kết cấu ─●─ 50      │
│ Flow │                                           │ ▸ Khuyết điểm ▸ Mắt/răng  │
│      │                                           │ ▸ Dáng mặt   ▸ Dáng người │
└──────┴───────────────────────────────────────────┴───────────────────────────┘
```
### 5.4 Sổ hướng dẫn (panel trượt)
```
┌ Sổ hướng dẫn ─────────────────────────────────────────── ✕ ┐
│ [Tìm trong hướng dẫn...                                  ]  │
│ Mục lục          │  # Chỉnh sửa cơ bản                      │
│ 00 Giới thiệu    │  ## Cân bằng trắng                       │
│ 01 Bắt đầu nhanh │  ...  Công thức: Da trắng kem            │
│ 03 Chỉnh sửa ... │  [Dùng thử ngay] (bật tool tương ứng)    │
└──────────────────┴──────────────────────────────────────────┘
```

## 6. Phím tắt (tóm tắt; đầy đủ ở [guide 11](user-guide/vi/11-phim-tat.md))
| Hành động | VI | Phím | EN |
|---|---|---|---|
| Hoàn tác / Làm lại | Hoàn tác / Làm lại | Ctrl+Z / Ctrl+Shift+Z | Undo / Redo |
| Trước/Sau (giữ) | Xem ảnh gốc | `\` | Peek original |
| Chia đôi trước/sau | Chia đôi | Y | Split view |
| Phóng to 100% / Vừa | Phóng to | Z | Zoom 100% / Fit |
| Cảnh báo cháy/tối | Cảnh báo | J | Clipping warning |
| Chấm sao | Sao | 0–5 | Rating |
| Chọn / Loại | Cờ | P / X / U | Pick / Reject / Unflag |
| Nhãn màu | Nhãn | 6–9 | Colour label |
| Xem toàn màn hình (Thư viện) | Toàn màn hình | F | Full-screen view |
| So sánh 2–4 ảnh (Thư viện, cờ `library-compare`) | So sánh | C | Compare |
| Cọ mask / Đường thẳng / Tròn | Mask | K / M / Shift+M | Brush / Linear / Radial |
| Chấm sửa / Clone / Xóa AI (Retouch; `C` khác phạm vi với So sánh ở Thư viện, REQ-U01-10) | Xóa | H / C / R | Spot heal / Clone / AI remove |
| Liquify | Liquify | L | Liquify |
| Đảo mask | Đảo | Ctrl+I | Invert mask |
| Chép / Dán thiết lập | Thiết lập | Ctrl+Shift+C / V | Copy / Paste settings |
| Đồng bộ | Đồng bộ | Ctrl+Shift+S | Sync |
| Tự động | Tự động | Ctrl+U | Auto |
| Hiện/ẩn bảng | Bảng | Tab | Toggle panels |
| Sổ hướng dẫn | Hướng dẫn | F1 | User guide |
| Đổi VI/EN | Ngôn ngữ | Ctrl+Alt+L | Switch language |
| Xuất ảnh | Xuất | Ctrl+E | Export |
| Đổi kích thước cọ | Cọ | [ ] | Brush size |

- Nhãn màu thứ 5 (tím) không có phím mặc định, chỉ chọn qua menu/bảng nhãn; phím 6–9 cho 4 nhãn còn lại (Q-U02-10).

## 7. Luồng điều hướng (Mermaid)
```mermaid
flowchart TD
  A[Mở app] --> B{Lần đầu?}
  B -- Có --> C[Onboarding: ngôn ngữ, thể loại, GPU, ảnh mẫu]
  B -- Không --> D[Thư viện]
  C --> D
  D --> E[Chọn ảnh]
  E --> F[Chỉnh sửa]
  F --> G{Cần retouch?}
  G -- Có --> H[Retouch]
  G -- Không --> I[Hiệu ứng]
  H --> I
  I --> J[Xuất]
  J --> D
  F -.F1.-> K[Sổ hướng dẫn]
  H -.F1.-> K
  K -.Dùng thử ngay.-> F
```
```mermaid
flowchart LR
  T[Rê chuột lên control] --> S[Tooltip ngắn sau 400ms]
  S --> L[Giữ 1.2s / Shift / icon ?]
  L --> R[Tooltip dài]
  R --> G[Xem hướng dẫn]
  G --> U[Sổ hướng dẫn mở đúng mục]
```
```mermaid
flowchart TD
  M{Chế độ}
  M --> O[Một chạm: Auto + Preset + Retouch nhanh]
  M --> B[Cơ bản: Basic + Màu + Làm mịn]
  M --> V[Chuyên sâu: Đường cong, HSL, Mask, Liquify tay]
  O <--> B
  B <--> V
```

## 8. Rủi ro UX & giảm thiểu
| ID | Rủi ro | Giảm thiểu |
|---|---|---|
| RISK-UX-01 | Tooltip dày đặc gây phiền | Độ trễ 400ms, tắt được, chỉ hiện dài khi chủ động |
| RISK-UX-02 | Người mới chọn Chuyên sâu rồi rối | Onboarding đề xuất chế độ; nút "Quay lại Cơ bản" |
| RISK-UX-03 | Nội dung tooltip sai/không chuẩn thẩm mỹ | Trend Curator duyệt; ghi rõ "điểm xuất phát" |
| RISK-UX-04 | Chuỗi EN quá dài vỡ layout | Test pseudo-locale +40% độ dài |
