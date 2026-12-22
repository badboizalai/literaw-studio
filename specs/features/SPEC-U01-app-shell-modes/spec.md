---
id: SPEC-U01
title: App shell — bố cục 5 module, panel, thanh trạng thái, phím tắt, 3 chế độ Một chạm / Cơ bản / Chuyên sâu
status: Approved
version: 0.3
owner: UX Lead (A) · Frontend/UX Engineer (R) · Tech Lead (C) · QA (C)
refs:
  fr: [FR-030, FR-004, FR-171, FR-180, FR-156, FR-164, FR-150]
  us: [US-019, US-003, US-097, US-101, US-089, US-093, US-103]
  nfr: [NFR-009, NFR-014, NFR-015, NFR-026, NFR-044, NFR-051, NFR-052, NFR-053, NFR-054, NFR-058]
  adr: [ADR-002, ADR-003, ADR-008]
---
# SPEC-U01 — App shell, layout, panels, 3 chế độ

> Thuật ngữ: `docs/05-ux/01_UX_PRINCIPLES_IA.md` (UX-002, §2 nguyên tắc 1 "tiết lộ dần", §3 IA 5 module, §5 wireframe, §6 phím tắt), `02_DESIGN_SYSTEM.md` (CMP-10, CMP-12, CMP-15, CMP-18, CMP-22, §4 trạng thái, §5 a11y), `03_TOOLTIP_SYSTEM_SPEC.md`. Hiến chương Điều 3.1, 3.4, 5, 6.1, 11. Nền tảng: SPEC-F04 (IPC, lỗi, event), SPEC-F05 (i18n, `HelpTip`, `use:help`), SPEC-F06 (log). DEC-007, DEC-010, DEC-011, DEC-028, DEC-030 áp dụng.

## 1. Bối cảnh & mục tiêu
Người mới (persona P6) bị "choáng" bởi hàng chục thanh trượt; người chuyên (P1, P4) cần mọi công cụ và phím tắt kiểu Lightroom. Shell là khung chung cho mọi màn hình: thanh trên (menu, 5 module, VI|EN), panel trái/phải, vùng ảnh, filmstrip, thanh trạng thái, host cho toast/dialog/tooltip, và **bộ đăng ký phím tắt**. Spec này cũng định nghĩa **cơ chế 3 chế độ** (Một chạm / Cơ bản / Chuyên sâu): chế độ chỉ ẩn/hiện control, không bao giờ đổi tham số. Nội dung từng panel thuộc U03 (Develop), R0x (Retouch), L0x (Effects/Preset), P12 (Export); shell chỉ cung cấp **registry** và luật hiển thị.

## 2. Phạm vi
- Trong phạm vi:
  - Cửa sổ Tauri v2 duy nhất (single-instance), kích thước tối thiểu 1366×768, DPI 100–200 %; skeleton hiển thị ngay khi khởi động.
  - Bố cục 6 vùng (thanh trên, panel trái, vùng làm việc, panel phải, filmstrip, thanh trạng thái), panel thu gọn/kéo rộng, `Tab` ẩn/hiện panel, lưu trạng thái bố cục.
  - Điều hướng 5 module (Thư viện, Chỉnh sửa, Retouch, Hiệu ứng, Xuất) không reload webview.
  - `PanelRegistry` + `UiLevel` (`oneclick | basic | advanced`), luật lọc theo chế độ, chấm "đang có chỉnh sửa ẩn", ghi nhớ chế độ.
  - `ShortcutRegistry` (định nghĩa hành động 1 lần, phạm vi global/module, an toàn với IME Telex/VNI), bảng tra phím tắt (`?`, `Ctrl+/`) tìm kiếm + in.
  - Định tuyến Undo/Redo toàn cục tới session đang mở (`dev_undo`/`dev_redo` của P13).
  - Kéo-thả tệp/thư mục vào cửa sổ; mở bằng đối số dòng lệnh / instance thứ hai (chuyển cho instance đang chạy).
  - Theme tối/sáng/tự động + cỡ chữ 100–150 % (cơ chế token; màn hình Cài đặt thuộc U09).
  - Nút VI|EN ở thanh trên và `Ctrl+Alt+L` (gọi `setLocale` của F05).
  - Thanh trạng thái (CMP-22): zoom, GPU, bộ nhớ, tác vụ nền; banner "chế độ suy giảm" (GPU mất, CPU fallback, thiếu bộ nhớ).
  - Host toast (CMP-10) và dialog (CMP-18); hiển thị `IpcError` qua `messageKey` (DEC-011).
  - Hộp thoại "Khôi phục phiên" sau khi app tắt không sạch (phần UI mà SPEC-P13 để lại cho U0x).
  - Landmark ARIA, thứ tự focus, `F6` chuyển vùng, focus ring.
- **Ngoài phạm vi (Out of scope):**
  - Nội dung panel Develop/Retouch/Effects/Export (U03, R0x, L0x, P12); lưới/loupe thư viện (U02); canvas/zoom/trước-sau (U04, P11).
  - Màn hình Cài đặt, đổi phím tắt, chọn GPU, quản lý cache (U09); onboarding & chọn trình độ (U07, FR-173); guide viewer (U06); hệ tooltip 3 tầng đầy đủ (F05/U05 — shell chỉ dùng).
  - Đăng ký "Open with"/liên kết tệp trong installer (D01); tray icon; nhiều cửa sổ; cửa sổ phụ màn hình thứ hai (v2).
  - Thanh menu native của Windows (dùng menu HTML trong webview; chuỗi native thuộc F05 REQ-F05-22).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U01-01 | Ubiquitous | Shell SHALL chia cửa sổ thành 6 vùng có landmark ARIA: thanh trên (`banner`: menu, tab 5 module, VI\|EN, nút Trợ giúp), panel trái (`complementary`), vùng làm việc (`main`), panel phải (`complementary`), filmstrip (`navigation`), thanh trạng thái (`contentinfo`); nhãn vùng lấy từ key i18n. | 01_UX §3, §5; NFR-054 |
| REQ-U01-02 | Ubiquitous | Ở kích thước cửa sổ 1366×768 với DPI 100–200 % và cỡ chữ 100–150 %, shell SHALL không có chữ bị cắt hoặc control chồng nhau; vùng làm việc SHALL rộng ≥ 480 px CSS; nội dung panel vượt chiều cao SHALL cuộn trong panel; pseudo-locale +40 % SHALL không tràn. | NFR-026, NFR-053, NFR-058, FR-180 |
| REQ-U01-03 | Event | WHEN người dùng chọn tab module (chuột, bàn phím, phím tắt), shell SHALL hiển thị module đó ≤ 100 ms (đã nạp trước) mà không reload webview, không đóng session ảnh đang mở và giữ vị trí cuộn của module cũ. | 01_UX §3, §7 |
| REQ-U01-04 | Ubiquitous | Shell SHALL cung cấp `PanelRegistry`: mỗi panel/control khai báo `{id, module, region, minLevel: UiLevel, order, toolKey, paramPaths[]}`; module khác SHALL chỉ đăng ký qua registry, không tự chèn DOM vào vùng của shell. | 01_UX §3; IMP-UI-011 |
| REQ-U01-05 | Event | WHEN người dùng đổi chế độ (segmented control CMP-15 hoặc phím tắt), shell SHALL hiển thị đúng các mục có `minLevel ≤ level` của module hiện tại trong ≤ 100 ms, và SHALL không phát `ParamChange`, không tạo entry History, không gọi command thay đổi tham số. | FR-030, UX-002, US-019 |
| REQ-U01-06 | State | WHILE chế độ là `oneclick`, panel trái + panel phải của module Chỉnh sửa SHALL có tổng ≤ 8 control tương tác (đếm theo luật trong `contracts/panel-registry.md` §3). | FR-030, US-019 |
| REQ-U01-07 | State | WHILE có tham số khác mặc định thuộc control đang bị ẩn bởi chế độ, shell SHALL hiển thị chấm báo "đang có chỉnh sửa ẩn" (có biểu tượng, không chỉ màu) trên tab chế độ cùng số nhóm bị ẩn; bấm chấm SHALL chuyển sang chế độ thấp nhất làm lộ các control đó. Tham số ẩn SHALL vẫn được áp vào ảnh. | 01_UX §2.1, UX-002 |
| REQ-U01-08 | Event | WHEN app khởi động lại, shell SHALL khôi phục chế độ, module cuối, trạng thái thu gọn/độ rộng panel và thư mục gần nhất từ `settings.ui` (ghi qua `settings_set`); lần đầu (chưa có giá trị) chế độ SHALL là `basic` cho tới khi U07 đặt khác. | FR-030, 06_DATA_MODEL §7 |
| REQ-U01-09 | Event | WHEN người dùng nhấn `Tab` (focus không ở ô nhập), shell SHALL ẩn/hiện đồng thời panel trái và phải; WHEN kéo mép panel, độ rộng SHALL thay đổi trong [240, 480] px CSS và được lưu. | 01_UX §6 |
| REQ-U01-10 | Ubiquitous | Mọi phím tắt SHALL đăng ký một lần trong `ShortcutRegistry` với `{actionId, keys[], scope: 'global' \| <module>, toolKey, enabledWhen}`; hai hành động cùng phạm vi (hoặc global với module) SHALL không dùng chung tổ hợp phím (kiểm tra tĩnh trong test). Kiểm tra xung đột SHALL chạy trên bảng **sau ghi đè** (REQ-U01-28); `applyOverrides` SHALL từ chối cặp xung đột chưa giải quyết (trả `ApplyReport.conflicts`) và bỏ hành động không tồn tại. | BR-033, FR-171, CHG-009 |
| REQ-U01-11 | State | WHILE focus nằm trong ô nhập văn bản/số hoặc IME đang soạn (`compositionstart`…`compositionend`), shell SHALL không kích hoạt phím tắt một-phím (chữ, số, `\`, `Tab`) — chỉ tổ hợp có `Ctrl`/`Alt` và `Esc`, `F1` còn hiệu lực. | 02_DESIGN §5 (IME Telex/VNI) |
| REQ-U01-12 | Event | WHEN người dùng nhấn `?` hoặc `Ctrl+/` (hoặc menu Trợ giúp › Phím tắt), shell SHALL mở bảng tra liệt kê mọi hành động trong registry theo phạm vi, nhãn theo locale hiện hành, tìm kiếm không dấu ≤ 100 ms, và in được (`window.print`, bản in không có nền tối). | FR-171, US-097 |
| REQ-U01-13 | Event | WHEN người dùng nhấn `Ctrl+Z` hoặc `Ctrl+Shift+Z`/`Ctrl+Y` ngoài ô nhập, shell SHALL gọi `dev_undo`/`dev_redo` cho session đang hiển thị (module Chỉnh sửa/Retouch/Hiệu ứng), hoặc undo thao tác thư viện của U02 (module Thư viện); WHEN không có gì để hoàn tác, SHALL không làm gì và không báo lỗi. Menu/tooltip hiển thị `Ctrl+Y` (DEC-041). | FR-150, US-103, 01_UX §6, DEC-041 |
| REQ-U01-14 | Event | WHEN người dùng thả thư mục vào cửa sổ, shell SHALL chuyển sang Thư viện và mở thư mục đó; WHEN thả 1 tệp ảnh được hỗ trợ, shell SHALL mở thư mục cha trong Thư viện và mở tệp ở Chỉnh sửa, preview đầu tiên (ảnh nhúng) hiển thị ≤ 2 s; IF tệp không được hỗ trợ THEN SHALL hiện toast `common.shell.drop.unsupported` và giữ nguyên màn hình. | FR-004, US-003 |
| REQ-U01-15 | Event | WHEN app được chạy với đường dẫn ảnh/thư mục làm đối số (Explorer "Open with", double-click), hoặc khi một instance thứ hai được chạy, instance đang chạy SHALL nhận đường dẫn, đưa cửa sổ lên trước và xử lý như REQ-U01-14; instance thứ hai SHALL thoát ≤ 1 s. | FR-004, ADR-002 |
| REQ-U01-16 | Event | WHEN `settings.theme` hoặc `settings.ui.font_scale` thay đổi (`settings://changed`), shell SHALL áp token theme (dark/light/auto theo Windows) và cỡ chữ 100–150 % ngay, không reload, không nháy trắng; theme mặc định SHALL là `dark` (nền trung tính design system §1). | FR-180, US-101, 02_DESIGN §1–2 |
| REQ-U01-17 | Event | WHEN người dùng bấm VI\|EN ở thanh trên hoặc `Ctrl+Alt+L`, shell SHALL gọi `i18n.setLocale` (F05) và mọi chuỗi của shell (kể cả menu đang mở, bảng phím tắt, landmark) SHALL đổi ≤ 200 ms. | FR-156, US-089, NFR-014 |
| REQ-U01-18 | Ubiquitous | Thanh trạng thái SHALL hiển thị: mức zoom của vùng ảnh (nếu có), trạng thái GPU (`tên` \| `CPU` \| `suy giảm`), bộ nhớ đang dùng (MB, cập nhật ≤ 1 Hz, định dạng `Intl`), và tác vụ nền đang chạy (số lượng + tiến độ từ `job://progress`); mỗi mục có tooltip. | 02_DESIGN CMP-22, DEC-030 |
| REQ-U01-19 | Unwanted | IF core phát `dev://degraded{reason}` hoặc `app_get_info` báo không có GPU THEN shell SHALL hiển thị banner không chặn (CMP-11 dạng thông tin) với lý do `common.shell.degraded.<reason>` và nút "Xem hướng dẫn"; banner SHALL đóng được và không lặp lại cùng lý do trong phiên. | Constitution 12.1, IMP-UI-021 |
| REQ-U01-20 | Ubiquitous | Shell SHALL cung cấp host toast (≤ 3 toast đồng thời, tự đóng 3 s trừ lỗi `error`/`fatal`, có nút hoàn tác khi hành động hỗ trợ) và host dialog (focus trap, `Esc` đóng, nút Primary rồi Hủy); mọi `IpcError` SHALL hiển thị qua `messageKey` + `params`, không hiển thị `detail`. | CMP-10, CMP-18, DEC-011, REQ-F04-05 |
| REQ-U01-21 | Ubiquitous | Mọi control tương tác của shell SHALL có `ToolKey` đủ 4 trường (`label`, `tooltip_short`, `tooltip_long`, `guide_anchor`) và gắn `use:help`; control vô hiệu SHALL có `disabledReasonKey`. | Constitution 6.1, FR-164, US-093, DEC-007, DEC-010 |
| REQ-U01-22 | Ubiquitous | Shell SHALL điều khiển được hoàn toàn bằng bàn phím: thứ tự `Tab` theo vùng trái→phải, trên→dưới; `F6`/`Shift+F6` chuyển giữa 6 vùng; focus ring 2 px luôn thấy; tương phản chữ ≥ 4,5:1 và thành phần UI ≥ 3:1 ở cả theme tối và sáng; tôn trọng `prefers-reduced-motion`. | NFR-051, NFR-052, Constitution 11 |
| REQ-U01-23 | Event | WHEN app khởi động, shell SHALL vẽ skeleton bố cục trước khi GPU/core sẵn sàng và SHALL tương tác được (nhận click module/menu) ≤ 3 s cold, ≤ 1,5 s warm (Tier B, SSD); khởi tạo GPU, quét thư mục gần nhất và nạp locale phụ SHALL chạy sau first-interactive, không chặn. | NFR-009 |
| REQ-U01-24 | Event | WHEN app khởi động sau lần tắt không sạch (cờ phiên còn trong `settings.ui.session` hoặc `app://crash-pending`), shell SHALL hiện dialog "Khôi phục phiên" liệt kê tên tệp (basename) các ảnh đang mở lần trước, cho "Mở lại" hoặc "Bỏ qua"; "Mở lại" SHALL mở lại các ảnh với tham số từ sidecar (P13) và module cuối. | TC-E2E-006, US-105 (UI), SPEC-P13 §2 |
| REQ-U01-25 | Unwanted | IF webview bị reload hoặc khởi động lại trong khi core còn chạy THEN shell SHALL khôi phục module, chế độ và session đang mở qua `app_get_state` mà không mất chỉnh sửa. | REQ-F04-15, TC-INT-IPC-010 |
| REQ-U01-26 | Ubiquitous | Riêng phần shell (webview + store, không ảnh mở, không thư mục) SHALL không đẩy RAM toàn app vượt NFR-015 (< 400 MB working set sau 60 s idle); shell SHALL không có polling > 1 Hz khi idle (CPU idle < 1 %). | NFR-015, Constitution 3.1 |
| REQ-U01-27 | Ubiquitous | Shell SHALL không tải tài nguyên từ mạng (font, icon, script nhúng cục bộ), tuân CSP của Tauri và chỉ gọi command trong capability allowlist. | NFR-044, Constitution 1.1 |
| REQ-U01-28 | Ubiquitous | `ShortcutRegistry.applyOverrides(preset, overrides)` SHALL tính bảng hiệu lực = nền (`shortcuts.default.json` ⊕ bộ preset) ⊕ ghi đè (`[]` = gỡ phím), từ chối ghi đè gây xung đột (phạm vi global↔module) hoặc dùng **phím dành riêng** (`Esc`, `F1`, `F6`, `Shift+F6`, `Alt+F4`, `Ctrl+Alt+Delete`, phím có `Win`, `Ctrl+,`, tổ hợp chỉ có phím bổ trợ; U01 sở hữu danh sách, U09 dùng để từ chối), bỏ `actionId` không tồn tại, và phát `onChange` để bảng tra (`?`/`Ctrl+/`) và menu cập nhật ngay. Phím mặc định mới xung đột với ghi đè người dùng: hành động mới không được gán phím và có thông báo (ghi đè người dùng thắng). | CHG-009, DEC-113 |
| REQ-U01-29 | State | WHILE IME đang soạn (Telex/VNI), bộ ghi phím (UI tùy chỉnh phím tắt, U09) SHALL không ghi nhận phím. | CHG-009, REQ-U01-11 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U01-01** (REQ-U01-01, -22) — Given shell ở module Chỉnh sửa (vi và en), When chạy axe-core và duyệt bằng bàn phím, Then có đúng 6 landmark có nhãn i18n, 0 vi phạm serious/critical, `F6` đi qua 6 vùng theo thứ tự và quay vòng, focus ring thấy ở mọi control.
  - Kiểm chứng: TC-E2E-021, TC-E2E-013, TC-UNIT-SHELL-001
- **AC-U01-02** (REQ-U01-02) — Given cửa sổ 1366×768 ở DPI 100/150/200 % × cỡ chữ 100/150 % × locale vi/en/vi-XA, When chụp ảnh màn hình 5 module, Then script phát hiện tràn (`scrollWidth > clientWidth` ở nhãn, phần tử chồng nhau) báo 0 lỗi và vùng làm việc ≥ 480 px CSS.
  - Kiểm chứng: TC-E2E-014, TC-E2E-SHELL-001
- **AC-U01-03** (REQ-U01-03) — Given ảnh đang mở ở Chỉnh sửa và lưới Thư viện đã cuộn tới ảnh 300, When chuyển Thư viện → Chỉnh sửa → Thư viện 20 lần, Then mỗi lần hiển thị ≤ 100 ms p95, không có `beforeunload`, `sessionId` không đổi, vị trí cuộn được giữ.
  - Kiểm chứng: TC-PERF-SHELL-001, TC-E2E-SHELL-002
- **AC-U01-04** (REQ-U01-04, -05) — Given registry mẫu (12 panel, `minLevel` khác nhau) và mock IPC ghi lại mọi command, When đổi `oneclick → basic → advanced → oneclick`, Then tập panel hiển thị đúng bảng kỳ vọng ở mỗi bước, 0 command thay đổi tham số, 0 event `dev://params-changed`, mỗi lần đổi ≤ 100 ms.
  - Kiểm chứng: TC-UNIT-UI-003, TC-UNIT-SHELL-002
- **AC-U01-05** (REQ-U01-06) — Given registry thật của module Chỉnh sửa ở chế độ `oneclick`, When đếm control theo luật `panel-registry.md` §3, Then ≤ 8; test fail nếu một PR đăng ký control `oneclick` thứ 9.
  - Kiểm chứng: TC-UNIT-SHELL-003, TC-E2E-009
- **AC-U01-06** (REQ-U01-07) — Given ảnh có `/curve/rgb` và `/hsl/red/s` khác mặc định, When chuyển sang `basic`, Then chấm "đang có chỉnh sửa ẩn" hiện kèm số 2 và biểu tượng, ảnh preview không đổi (hash khung giống trước khi đổi chế độ); bấm chấm → chế độ `advanced`, 2 panel hiện.
  - Kiểm chứng: TC-UNIT-SHELL-004, TC-E2E-009
- **AC-U01-07** (REQ-U01-08, -09) — Given chế độ `advanced`, panel phải rộng 400 px, panel trái thu gọn, module Retouch, When thoát và mở lại app, Then cả 4 trạng thái được khôi phục; Given settings rỗng, Then chế độ `basic`; `Tab` ẩn/hiện panel, nhưng `Tab` trong ô nhập số chỉ chuyển focus.
  - Kiểm chứng: TC-UNIT-SHELL-005, TC-E2E-SHELL-003
- **AC-U01-08** (REQ-U01-10) — Given toàn bộ `contracts/shortcuts.default.json`, When chạy kiểm tra xung đột, Then 0 cặp trùng tổ hợp trong cùng phạm vi hoặc giữa global và module; thêm cặp trùng giả lập → test fail chỉ rõ `actionId`.
  - Kiểm chứng: TC-UNIT-SHELL-006
- **AC-U01-09** (REQ-U01-11) — Given focus trong ô tìm kiếm và bàn phím Telex đang gõ "tooong" (composition), When gõ `\`, `p`, `5`, `Tab`, Then không hành động nào trong registry được gọi; `Ctrl+Z` trong ô nhập chỉ hoàn tác văn bản của ô.
  - Kiểm chứng: TC-UNIT-SHELL-007, TC-E2E-013
- **AC-U01-10** (REQ-U01-12) — Given locale vi, When nhấn `?`, gõ "hoan tac", Then thấy "Hoàn tác" (Ctrl+Z) trong ≤ 100 ms; đổi sang en khi bảng đang mở → nhãn đổi; lệnh in tạo trang nền trắng (snapshot CSS print).
  - Kiểm chứng: TC-UNIT-SHELL-008, TC-E2E-SHELL-004
- **AC-U01-11** (REQ-U01-13) — Given đã chỉnh 3 bước ở Chỉnh sửa, When nhấn `Ctrl+Z` 2 lần rồi `Ctrl+Y` và `Ctrl+Shift+Z`, Then mock IPC nhận đúng `dev_undo, dev_undo, dev_redo, dev_redo` với `sessionId` hiện tại; ở Thư viện, `Ctrl+Z` gọi undo của thư viện (U02), không gọi `dev_undo`.
  - Kiểm chứng: TC-UNIT-SHELL-009, TC-UNIT-UI-004
- **AC-U01-12** (REQ-U01-14, -15) — Given app đang chạy, When kéo thả thư mục 50 RAF, Then Thư viện mở thư mục đó; When thả `IMG_0001.ARW`, Then Chỉnh sửa mở tệp và ảnh nhúng hiển thị ≤ 2 s; When thả `notes.docx`, Then toast `common.shell.drop.unsupported`; When chạy `literaw.exe "D:\Ảnh cưới\IMG 1.RAF"` lần hai, Then cửa sổ cũ lên trước, mở ảnh, process mới thoát ≤ 1 s.
  - Kiểm chứng: TC-E2E-SHELL-005, TC-E2E-018, TC-UNIT-SHELL-014
- **AC-U01-13** (REQ-U01-16) — Given theme `dark`, When đổi sang `light` và cỡ chữ 150 % qua `settings_set`, Then token CSS đổi trong 1 khung hình (không khung trắng toàn màn hình khi quay video 60 FPS), font-size gốc = 150 %; `auto` theo `prefers-color-scheme`.
  - Kiểm chứng: TC-UNIT-SHELL-010, TC-E2E-SHELL-001
- **AC-U01-14** (REQ-U01-17) — Given menu Tệp đang mở và bảng phím tắt đang hiển thị, When bấm VI\|EN, Then 100 % text node của shell đổi ngôn ngữ ≤ 200 ms (DOM walker như AC-F05-01).
  - Kiểm chứng: TC-E2E-002, TC-PERF-I18N-001
- **AC-U01-15** (REQ-U01-18, -19) — Given mock `app_get_info` (GPU "Intel Iris Xe") và event `job://progress{kind:'export.batch', done:3,total:10}`, When render thanh trạng thái, Then hiển thị GPU, "3/10", bộ nhớ dạng `1.234 MB` (vi) / `1,234 MB` (en) và cập nhật ≤ 1 lần/s; When phát `dev://degraded{reason:'cpu_fallback'}` 2 lần, Then banner hiện 1 lần, đóng được.
  - Kiểm chứng: TC-UNIT-SHELL-011, TC-E2E-012
- **AC-U01-16** (REQ-U01-20) — Given 5 lỗi `IpcError` liên tiếp (warning) và 1 `fatal`, When hiển thị, Then tối đa 3 toast đồng thời, toast warning tự đóng sau 3 s ± 0,2 s, lỗi fatal mở dialog; không chuỗi `detail` nào xuất hiện trong DOM.
  - Kiểm chứng: TC-UNIT-SHELL-012
- **AC-U01-17** (REQ-U01-21) — Given build UI, When chạy `literaw/require-help-key` và `i18n-check`, Then mọi control trong `ui/src/lib/shell/**` có `ToolKey` tồn tại đủ 4 trường vi/en và `guide_anchor` hợp lệ; control vô hiệu có `disabledReasonKey`.
  - Kiểm chứng: TC-UNIT-SHELL-013, TC-E2E-003
- **AC-U01-18** (REQ-U01-23, -26) — Given Tier B, SSD, Windows 11, When khởi động lạnh (sau reboot) và ấm 10 lần, Then first-interactive p95 ≤ 3 s cold / ≤ 1,5 s warm; sau 60 s idle không ảnh mở working set tổng (app + WebView2) < 400 MB và CPU < 1 %.
  - Kiểm chứng: TC-PERF-SHELL-002, TC-PERF-SHELL-003
- **AC-U01-19** (REQ-U01-24) — Given 2 ảnh đang mở và process bị kill -9, When mở lại app, Then dialog liệt kê 2 basename (không đường dẫn đầy đủ); "Mở lại" mở 2 session với tham số đúng như sidecar; "Bỏ qua" không mở gì và dialog không hiện lần sau.
  - Kiểm chứng: TC-E2E-006, TC-E2E-SHELL-006, TC-UNIT-SHELL-015
- **AC-U01-20** (REQ-U01-25) — Given session đang mở ở Retouch chế độ `advanced`, When reload webview (devtools/`location.reload` trong test build), Then UI trở lại Retouch, `advanced`, cùng `sessionId`, params bằng trước reload.
  - Kiểm chứng: TC-INT-IPC-010, TC-E2E-SHELL-007
- **AC-U01-21** (REQ-U01-27) — Given chặn mạng hoàn toàn (firewall), When chạy toàn bộ E2E shell, Then 0 request mạng ngoài `ipc://`/`literaw://`/`tauri://` và không lỗi tải font/icon.
  - Kiểm chứng: TC-E2E-016, TC-INT-IPC-009
- **AC-U01-22** (REQ-U01-10, -28, -29) — Given preset `lightroom` + ghi đè `{ "edit.sync": ["Ctrl+Alt+KeyS"], "library.flag_pick": [] }`, When `applyOverrides`, Then bảng hiệu lực = nền ⊕ preset ⊕ ghi đè, `library.flag_pick` không còn phím; ghi đè trùng tổ hợp khác phạm vi/global hoặc dùng phím dành riêng (`Esc`, `F1`, `F6`, `Ctrl+,`, phím `Win`, chỉ phím bổ trợ) → bị từ chối trong `ApplyReport.conflicts`; `actionId` không tồn tại bị bỏ; kiểm tra tĩnh AC-U01-08 chạy lại trên bảng sau ghi đè vẫn 0 cặp trùng; khi IME đang soạn, bộ ghi phím không ghi nhận phím.
  - Kiểm chứng: TC-UNIT-SHELL-016 (`applyOverrides`: preset + ghi đè, xung đột, IME, phím dành riêng)

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Khởi động → tương tác | ≤ 3 s cold, ≤ 1,5 s warm (p95, Tier B; mục tiêu nội bộ PERF-08 < 2,5 s cold, Q-U01-04) | `performance.mark` + log core | TC-PERF-SHELL-002 |
| Đổi module / đổi chế độ | ≤ 100 ms p95 | Playwright trace | TC-PERF-SHELL-001 |
| Đổi ngôn ngữ (phần shell) | ≤ 200 ms | DOM walker | TC-PERF-I18N-001 |
| RAM idle toàn app | < 400 MB (mục tiêu nội bộ < 300 MB) | Performance Counter 60 s | TC-PERF-SHELL-003 |
| CPU idle | < 1 % | Performance Counter | TC-PERF-SHELL-003 |
| Kích thước bundle JS shell (gzip) | ≤ 250 KB (không gồm locale) | vite build report | TC-PERF-SHELL-004 |
| Độ chính xác màu | Không áp dụng (shell không vẽ pixel ảnh) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Tool-leaf mới (4 trường, DEC-007): `common.nav.{library,edit,retouch,effects,export}`, `edit.mode.hidden_edits`, `view.panel.{left,right,filmstrip,resize}`, `view.status.{zoom,gpu,memory,jobs}`, `common.shell.{language,shortcuts,help,menu}`. Dùng lại: `edit.mode.{oneclick,basic,advanced}`, `common.menu.*`, `common.module.*`, `common.button.*`, `common.toast.*`.
- Chuỗi thường mới: `common.shell.region.{top,left,main,right,filmstrip,status}`, `common.shell.drop.{hint,unsupported}`, `common.shell.degraded.{gpu_lost,cpu_fallback,low_memory,gpu_switch,lut_missing,ai_unavailable,no_gpu}` (đủ mọi giá trị `DegradeReason` đã merge, DEC-173, + `no_gpu` từ `app_get_info`), `common.shell.restore_session.{title,body,reopen,dismiss}`, `common.shell.shortcuts_sheet.{title,search,print,scope_global}`, `common.shell.hidden_edits_count` (ICU plural). Bỏ key tạm `common.shell.placeholder` khi T-U01-02 thay `App.svelte` (Q-U01-07).
- Hướng dẫn (anchor có sẵn): `03-chinh-sua-co-ban#che-do-su-dung`, `00-gioi-thieu#ba-che-do`, `11-phim-tat#bang-phim-tat`, `01-bat-dau-nhanh#doi-ngon-ngu`, `12-cau-hoi-thuong-gap#faq-loi`.
- Văn phong: chế độ được giới thiệu là "cách xem", trấn an "đổi chế độ không làm mất chỉnh sửa".
- A11y: REQ-U01-01, -11, -22; segmented control chế độ là `radiogroup` có `aria-checked`; chấm chỉnh sửa ẩn có `aria-label` (ICU plural).
- Rào chắn thẩm mỹ: không áp dụng.

## 7. Dữ liệu & hợp đồng
- `contracts/ui-state.schema.json` — phần `settings.ui` do shell sở hữu (`level`, `module`, `panels`, `font_scale`, `last_folder_id`, `session`).
- `contracts/shell_types.ts` — `UiLevel`, `ModuleId`, `PanelDescriptor`, `PanelRegistry`, `ShortcutAction`, `ShortcutRegistry`, `ShellStore`, `ToastApi`, `DialogApi`.
- `contracts/panel-registry.md` — luật lọc theo chế độ, luật đếm control (REQ-U01-06), bảng phân bổ panel → `minLevel` (theo 01_UX §3).
- `contracts/shortcuts.default.json` — bảng phím tắt mặc định (01_UX §6 + guide 02/11), phạm vi, `toolKey`. CHG-008/009 thêm `settings.open` (`Ctrl+,`) và `batch.autosync.toggle` (`Ctrl+Alt+Shift+S`, khớp SPEC-U08); chuyển module `Ctrl+Alt+1…5` (Q-U01-02; `G`/`D` chỉ ở bộ `lightroom` của U09); `Ctrl+Shift+C/V/S` đã có (`edit.copy_settings|paste_settings|sync`). Thanh trạng thái `view.status.jobs` hiển thị số job (U08).
- IPC dùng (F04/05_API_CONTRACTS): `app_get_info`, `app_get_state`, `settings_get`, `settings_set`, `dev_undo`, `dev_redo`, `lib_open_path` (U02 hiện thực theo `library_ipc.rs` — `{path}` → `{folderId, imageId?}`), `app_get_memory` (mới, U01); event `settings://changed`, `app://locale-changed`, `app://crash-pending`, `dev://degraded`, `job://progress|done|failed|cancelled`, `app://open-paths` (mới: `{paths: string[]}` từ single-instance, ≤ 16 KB/event, chia lô nếu dài). Command/event mới đăng ký ở `crates/literaw-app/src/ipc/mod.rs` và ghi vào `docs/07-engineering/05_API_CONTRACTS.md` trong cùng PR (§15, Q-U01-10).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: F04 (bindings, `IpcError`), F05 (`I18n`, `HelpTip`, lint), F06 (log front-end), P13 (`dev_undo/redo`, cờ phiên), U02 (`lib_open_path`, undo thư viện). Tiêu thụ: U03–U09, R0x, L0x, P12 đăng ký panel/phím tắt qua registry.
- Rủi ro: WebView2 RAM nền (~150 MB) chiếm phần lớn ngân sách NFR-015 (RISK-008) → đo sớm từ T-U01-01; không dùng thư viện UI nặng.
- Rủi ro: IME Telex/VNI phát `keydown` khác nhau giữa bộ gõ (Unikey, EVKey, bộ gõ Windows) → test E2E trên cả 3.
- Rủi ro: plugin single-instance/deep-link Tauri v2 hành vi khác nhau khi chạy per-user (NFR-028) → kiểm trong ma trận installer D01.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-U01-01 — Phím Redo: FR-150 ghi `Ctrl+Y`, 01_UX §6 ghi `Ctrl+Shift+Z`. Spec hỗ trợ **cả hai** (REQ-U01-13). Đề xuất DEC mới. — UX Lead + Tech Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** hỗ trợ **cả hai** (`Ctrl+Y`, `Ctrl+Shift+Z`), menu/tooltip hiển thị `Ctrl+Y` — đã chốt bởi DEC-041; `shortcuts.default.json` đặt `Ctrl+KeyY` lên đầu.
- [x] Q-U01-02 — Phím chuyển module chưa có trong 01_UX §6. Đề xuất `G` (Thư viện lưới), `D` (Chỉnh sửa) như Lightroom (BR-033) + `Ctrl+1…5`. — UX Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** mặc định (bộ `literaw`) dùng **`Ctrl+Alt+1…5`** (Thư viện, Chỉnh sửa, Retouch, Hiệu ứng, Xuất); **không** dùng `Ctrl+1…5` vì `Ctrl+0`/`Ctrl+1` là phím zoom của U04 (SPEC-P11 §6 Approved, REQ-U04-04) ở phạm vi `edit`/`retouch`/`effects` → xung đột global↔module (REQ-U01-10). `G`/`D` chỉ có trong bộ `lightroom` (SPEC-U09 `shortcuts.lightroom.json`), không đặt phím một-chữ global ở mặc định. Bỏ cờ `proposed`.
- [x] Q-U01-03 — Luật đếm "≤ 8 control" (FR-030): danh sách preset tính là 1 control? nút Tự động, thanh Mức độ, Retouch nhanh, chọn Ngữ cảnh, Trước/Sau có tính không? Spec đề xuất luật ở `panel-registry.md` §3 (chỉ đếm control trong panel phải, danh sách = 1). — UX Lead + BA — S2 → **Chốt 2026-12-20 (CHG-0027):** theo `panel-registry.md` §3: đếm **panel trái + phải** của module Chỉnh sửa (chặt hơn "chỉ panel phải" — `preset.browser` ở panel trái); danh sách preset = 1; nút Tự động, thanh Mức độ, Retouch nhanh, chọn Ngữ cảnh **tính**; Trước/Sau, zoom, tab module, chọn chế độ, Hoàn tác/Làm lại **không tính**. REQ-U01-06 sửa theo.
- [x] Q-U01-04 — Ngân sách khởi động: NFR-009 (< 3 s cold, < 1,5 s warm) vs `08-qa/06_PERFORMANCE_TEST_PLAN.md` PERF-08 (< 2,5 s cold). Spec dùng NFR-009; đề xuất DEC đồng bộ PERF-08. — QA + PM — S2 → **Chốt 2026-12-20 (CHG-0027):** cổng chấp nhận giữ **NFR-009** (≤ 3 s cold, ≤ 1,5 s warm, p95 Tier B) — yêu cầu SRS; PERF-08 (< 2,5 s cold) ghi là **mục tiêu nội bộ** ở §5, không làm fail AC-U01-18. Đồng bộ PERF-08 ↔ NFR-009 vẫn chờ PO (06_CONSISTENCY "Chờ PO"); PO chọn 2,5 s ⇒ CHG.
- [x] Q-U01-05 — Giá trị `ui_level`: `06_DATA_MODEL §7` dùng `"basic"` nhưng không liệt kê tập giá trị; spec chốt `oneclick | basic | advanced` khớp key `edit.mode.*`. — Tech Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** `settings.ui.level` ∈ `oneclick | basic | advanced`, mặc định `basic` — khớp `edit.mode.*` (locales), SPEC-U07 REQ-U07-12 và SPEC-U09 `settings.schema.json` (`ui` `x-owner: SPEC-U01`).
- [x] Q-U01-06 — Phím `C`: guide 02 dùng cho So sánh (Thư viện), 01_UX §6 dùng cho Clone (Retouch). Spec cho phép vì khác phạm vi module (REQ-U01-10); UX xác nhận. — UX Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** cho phép: `C` = So sánh (phạm vi `library`) và Clone (phạm vi `retouch`) — khác phạm vi module, hợp lệ theo REQ-U01-10; 01_UX §6 đã ghi rõ.
- [x] Q-U01-07 — Key `app.shell.placeholder.label` đang ở module `app` không thuộc danh sách module của REQ-F05-04; đề xuất chuyển sang `common.shell.*` khi T-U01 thay placeholder. — Content + Frontend Lead (F05) — S2 → **Chốt 2026-12-20 (CHG-0027):** đã xử lý một phần: T-F05-05 (#24) đổi key thành `common.shell.placeholder.label`; T-U01-02 thay `App.svelte` và **xóa** key `common.shell.placeholder` (vi/en) cùng test `ui/tests/app.test.ts`.
- [x] Q-U01-08 — Kết hợp cỡ chữ 150 % (FR-180) với 1366×768: cho phép panel cuộn dọc nhưng không cắt chữ (REQ-U01-02); UX xác nhận mức chấp nhận. — UX Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** chấp nhận REQ-U01-02 như viết: ở 1366×768 + cỡ chữ 150 % panel được cuộn dọc, **không** cắt chữ, không chồng control, vùng làm việc ≥ 480 px; kiểm bằng ma trận AC-U01-02.
- [x] Q-U01-09 — Dialog "Khôi phục phiên": SPEC-P13 §2 giao cho "U0x"; spec này nhận (REQ-U01-24). Cần cờ phiên do core ghi (đề xuất `settings.ui.session.open_images` ghi khi mở/đóng ảnh) — Tech Lead xác nhận nơi lưu. — Tech Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** theo plan §2.7: core ghi `settings.ui.session = {clean_exit, open_images: [imageId] (≤ 3), module}` qua `SettingsStore` (SPEC-U09, ghi nguyên tử) khi mở/đóng ảnh và thoát sạch; **không** lưu tên tệp/đường dẫn (basename lấy qua `lib_get_summary` U02). Rust `UiSettings` đặt cạnh `Settings` v2 ở `crates/literaw-core/src/settings/ui.rs`.
- [x] Q-U01-10 — Event mới `app://open-paths` và command `lib_open_path` cần bổ sung vào `05_API_CONTRACTS` (thủ tục contract §15). — Tech Lead — S2 → **Chốt 2026-12-20 (CHG-0027):** `lib_open_path` do SPEC-U02 (Approved, `library_ipc.rs`, T-U02-04) hiện thực; `app_get_memory` và event `app://open-paths` do T-U01-10/T-U01-12 thêm: đăng ký ở `crates/literaw-app/src/ipc/mod.rs`, `bindings.ts` sinh lại, cập nhật `05_API_CONTRACTS` trong cùng PR theo §15 (tăng minor `apiVersion`).
