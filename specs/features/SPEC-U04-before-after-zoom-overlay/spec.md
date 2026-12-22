---
id: SPEC-U04
title: Vùng ảnh (canvas) — trước/sau (giữ \, chia đôi, cạnh nhau), zoom Fit/100 %/200 % và pan, overlay cảnh báo cháy/tối và overlay mask, host công cụ trên ảnh
status: Approved
version: 0.2
owner: Frontend/UX Engineer (A, R) · Tech Lead (C — IPC/khung hình) · GPU Engineer (C — before frame, tile) · UX Lead (C) · QA (C)
refs:
  fr: [FR-027, FR-028, FR-029, FR-070]
  us: [US-020, US-021, US-022, US-031, US-048]
  nfr: [NFR-004, NFR-005, NFR-026, NFR-033, NFR-051, NFR-052, NFR-054]
  adr: [ADR-002, ADR-003, ADR-005]
---
# SPEC-U04 — Canvas: trước/sau, zoom 100 %, overlay cháy sáng và mask

> Thuật ngữ & nguồn: `docs/05-ux/01_UX_PRINCIPLES_IA.md` (UX-005 "Trước/Sau luôn 1 phím", §2 nguyên tắc 3, §6 phím tắt `\`, `Y`, `Z`, `J`, `O`), `02_DESIGN_SYSTEM.md` (CMP-06 Overlay mask, CMP-07 Trước/Sau chia đôi, `--clip-highlight`, `--clip-shadow`, `--mask-overlay`, §5 "không chỉ bằng màu"). Hiến chương Điều 3.4, 7.3 (mọi retouch có trước/sau), 11. Nền tảng: SPEC-F02 (`PreviewSink`/`FrameSource`), SPEC-P11 (pyramid, `dev_set_viewport`, tile 512², ≥ 55 FPS, tile đầu ≤ 200 ms), SPEC-M01 (dữ liệu α và chế độ overlay `mask_set_overlay`/`literaw://mask/…`), SPEC-U01 (thanh trạng thái, `ShortcutRegistry`). Quyết định áp dụng: DEC-007, DEC-010, DEC-023, DEC-028, DEC-030, DEC-045, DEC-061, DEC-099, DEC-100, DEC-162, DEC-170, DEC-175; duyệt ở CHG-0033.

## 1. Bối cảnh & mục tiêu
Mọi module xử lý ảnh (Chỉnh sửa, Retouch, Hiệu ứng) dùng chung một vùng ảnh. Người dùng cần: so sánh trước/sau tức thì để tránh "quá tay" (UX-005, Hiến chương 7.3), phóng 100 % để kiểm tra nét mắt và da (US-022), thấy vùng cháy sáng/mất tối (US-021), và thấy mask đang tác động ở đâu (US-048). Core (P11) đã lo pixel nào cần render; spec này là **lớp hiển thị và tương tác**: biến đổi viewport tức thì phía UI (pan/zoom mượt mà không chờ core), ghép các lớp (ảnh → cảnh báo cháy → mask → tay nắm công cụ → nhãn), hiển thị khung "Trước" do core render ở cùng viewport, và cung cấp `CanvasToolHost` để U03/M01/R0x cắm công cụ (eyedropper, TAT, crop, cọ) với phép đổi tọa độ chính xác.

## 2. Phạm vi
- Trong phạm vi:
  - Component `ImageCanvas` (WebGL2) nhận khung từ `FrameSource` (F02/P11), bỏ khung `gen` cũ, hiển thị sắc nét ở DPR 1–2.
  - Zoom: Vừa khung (Fit), Lấp đầy (Fill), 100 %, 200 %, phóng/thu theo bậc; `Z` chuyển Fit ↔ 100 % tại con trỏ; `Ctrl+0`, `Ctrl+1`, `Ctrl++`, `Ctrl+-`; Ctrl+cuộn quanh con trỏ; chỉ số zoom ở thanh trạng thái (U01).
  - Pan: kéo (khi ảnh lớn hơn khung), `Space`+kéo khi đang dùng công cụ, phím mũi tên, cuộn chuột; biến đổi tức thì phía UI + đồng bộ `dev_set_viewport` theo khung hình.
  - Trước/Sau: giữ `\` (xem "Trước" tạm thời), chế độ chia đôi `Y` (thanh chia kéo được, dọc/ngang), chế độ cạnh nhau (2 khung đồng bộ zoom/pan), nhãn "Gốc"/"Đã chỉnh"; nền so sánh `original` (mặc định nguồn) hoặc `pre_retouch` (ở module Retouch).
  - Khung "Trước" do core render cùng viewport (`variant:'before'`), chuẩn bị trước khi rảnh để phản hồi ≤ 100 ms.
  - Overlay cảnh báo cháy/tối `J` (tính trên khung hiển thị, có họa tiết sọc, không chỉ màu).
  - **Ghép** overlay mask (chế độ `red`/`bw`/`color_on_bw` do M01 định nghĩa) đúng vị trí ở mọi zoom/pan; phím `O` định tuyến tới M01.
  - `CanvasToolHost`: đăng ký công cụ, đổi tọa độ CSS ↔ khung hiển thị V ↔ chuẩn hóa, lớp vẽ tay nắm, con trỏ, độc quyền công cụ, `Space` tạm pan, `Esc`.
- **Ngoài phạm vi (Out of scope):**
  - Render pyramid/tile, chọn level, ngân sách bộ nhớ (P11); cơ chế chuyển khung qua ranh giới tiến trình (F02).
  - Dữ liệu α của mask, nút/chế độ overlay trong bảng Mask, công cụ vẽ mask (M01 — DEC-100, Q-U04-02); overlay điểm mốc khuôn mặt/liquify (R05); vùng ảnh trong Thư viện/so sánh 2–4 ảnh (U02, FR-016).
  - Histogram, readout pixel (U03); soft-proof (`view.softproof.main`, P04/v1); điều hướng mini-map (v1.x).
  - Lưu bền trạng thái so sánh/zoom (sidecar hay `index.db`) — 1.0 chỉ nhớ trong phiên (Q-U04-04); chọn snapshot làm "Trước" — hoãn v1.x (Q-U04-03).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U04-01 | Event | WHEN `dev://preview-frame` đến cho session đang hiển thị, canvas SHALL hiển thị khung có `gen` lớn nhất đã nhận trong khung hình kế tiếp và SHALL bỏ mọi khung có `gen` nhỏ hơn hoặc thuộc session khác. | DEC-028, REQ-P11-23, REQ-F02-04 |
| REQ-U04-02 | Ubiquitous | Mức zoom 100 % SHALL nghĩa là 1 pixel ảnh (sau crop) = 1 pixel thiết bị (CSS px × `devicePixelRatio`); backing store của canvas SHALL bằng kích thước CSS × DPR để ảnh không bị nội suy thêm ở 100 % và 200 %. | FR-029, NFR-026, REQ-P11-06 |
| REQ-U04-03 | Event | WHEN người dùng chọn Fit, Fill, 100 %, 200 %, phóng/thu theo bậc (`Ctrl++`/`Ctrl+-`, bậc 1/16 … 1600 %) hoặc `Ctrl+cuộn`, canvas SHALL áp biến đổi mới trong khung hình kế tiếp bằng cách co giãn texture hiện có quanh tâm zoom (con trỏ, hoặc tâm khung khi dùng bàn phím) rồi thay bằng khung đúng level khi core gửi tới. | FR-029, NFR-005 |
| REQ-U04-04 | Event | WHEN người dùng nhấn `Z`, canvas SHALL chuyển Fit ↔ 100 % giữ điểm ảnh dưới con trỏ (hoặc tâm) cố định trên màn hình; `Ctrl+0` = Fit, `Ctrl+1` = 100 %. | 01_UX §6, `view.zoom.fit` |
| REQ-U04-05 | Event | WHEN zoom đạt ≥ 100 %, tile đầu tiên ở level L0 SHALL hiển thị ≤ 200 ms p95 (Tier B) và vùng chưa có tile SHALL hiển thị bản phóng tạm từ level thấp hơn (không ô trống/đen). | NFR-005, US-022, REQ-P11-07, REQ-P11-08 |
| REQ-U04-06 | State | WHILE người dùng pan hoặc zoom, canvas SHALL vẽ ≥ 55 FPS (p5 thời gian khung ≤ 18 ms) bằng biến đổi texture phía UI và SHALL gửi `dev_set_viewport{quality:'interactive'}` tối đa 1 lần/khung hình; WHEN dừng 120 ms, SHALL gửi `quality:'settled'`. | NFR-005, US-031, REQ-P02-16 |
| REQ-U04-07 | Ubiquitous | Pan SHALL được kẹp sao cho ít nhất 25 % khung ảnh còn thấy; phím mũi tên pan 10 % khung (Shift 50 %), cuộn chuột pan dọc, Shift+cuộn pan ngang; ở Fit pan SHALL bị vô hiệu. | FR-029, NFR-051 |
| REQ-U04-08 | Event | WHEN người dùng giữ `\` (ngoài ô nhập), canvas SHALL hiển thị khung "Trước" ở cùng viewport trong ≤ 100 ms p95 và nhãn "Gốc"; WHEN nhả phím, SHALL quay về "Đã chỉnh" trong ≤ 1 khung hình; thao tác SHALL không đổi tham số, không tạo History. | FR-028, US-020, UX-005, Constitution 7.3 |
| REQ-U04-09 | Event | WHEN người dùng chọn chế độ chia đôi (`Y` hoặc nút), canvas SHALL hiển thị "Trước" ở một phía và "Đã chỉnh" ở phía kia của thanh chia (dọc mặc định; `Shift+Y` đổi ngang), cả hai cùng viewport sao cho pixel tại cùng tọa độ màn hình tương ứng cùng pixel ảnh (lệch ≤ 0 px thiết bị). | FR-028, CMP-07 |
| REQ-U04-10 | Event | WHEN người dùng kéo thanh chia (chuột, hoặc `←/→`/`↑/↓` khi thanh chia có focus, bước 1 %, Shift 10 %), canvas SHALL di chuyển thanh chia ≥ 55 FPS mà không yêu cầu render mới từ core. | FR-028 "chế độ chia đôi hiển thị đúng pixel" |
| REQ-U04-11 | Optional | WHERE chế độ cạnh nhau được chọn, canvas SHALL chia vùng làm việc thành 2 khung bằng nhau ("Trước" trái/trên, "Đã chỉnh" phải/dưới) với zoom/pan đồng bộ; zoom 100 % SHALL áp cho cả hai. | 01_UX §2 nguyên tắc 3, CMP-07 |
| REQ-U04-12 | Ubiquitous | Khung "Trước" SHALL do core render bằng cùng pipeline, cùng viewport và level, với tham số = mặc định của loại nguồn (`base:'original'`) nhưng **giữ nguyên section `geometry`** (crop, xoay, phối cảnh) để hai khung thẳng hàng; WHERE module là Retouch, người dùng SHALL chọn được `base:'pre_retouch'` (tham số hiện tại với section `retouch`/`heal` về mặc định). | Constitution 7.3, FR-028 |
| REQ-U04-13 | Event | WHEN một ảnh đã mở và không có tương tác trong ≥ 500 ms, canvas SHALL yêu cầu core chuẩn bị khung "Trước" cho viewport hiện tại với ưu tiên thấp (`dev_compare_set{mode:'prepare'}`); khung chuẩn bị SHALL chỉ bị vô hiệu khi viewport/level, `base` hoặc section `geometry` đổi (không vô hiệu khi tham số khác đổi); riêng `base:'pre_retouch'` còn vô hiệu khi section khác `retouch`/`heal` đổi (`ipc-view.md` §3). | REQ-U04-08, NFR-004 |
| REQ-U04-14 | Ubiquitous | Trạng thái so sánh (chế độ, vị trí/hướng thanh chia, `base`) SHALL chỉ là trạng thái xem: không phát `dev_set_params`, không ghi sidecar; SHALL được nhớ theo ảnh trong phiên làm việc và khi quay lại ảnh đó. | 01_UX §2 nguyên tắc 3, Constitution 2.1 |
| REQ-U04-15 | Event | WHEN người dùng bật cảnh báo cháy/tối (`J`, nút `view.clipping.warning`, hoặc chỉ báo histogram U03), canvas SHALL phủ trong ≤ 1 khung hình: định nghĩa chung với U03 (DEC-099, Q-U04-06): pixel có ít nhất 1 kênh = 255 của khung hiển thị 8-bit bằng `--clip-highlight` kèm sọc chéo, pixel có mọi kênh = 0 bằng `--clip-shadow` kèm chấm; overlay SHALL áp cho cả khung "Trước" khi đang so sánh và SHALL không ảnh hưởng export. | FR-027, US-021, 02_DESIGN §5 |
| REQ-U04-16 | Event | WHEN M01 đặt chế độ overlay khác `off` cho mask đang chọn (phím `O`, nút trong bảng Mask, hoặc đang kéo tham số mask), canvas SHALL tải `literaw://mask/{sessionId}/{maskId}?v=<paramsVersion>` và ghép theo chế độ (`red`: màu `--mask-overlay` với độ phủ 0,5·α; `bw`: xám = round(255·α); `color_on_bw`), thẳng hàng với ảnh ≤ 1 px CSS ở mọi zoom/pan, và cập nhật ≤ 1 khung hình sau khi ảnh α mới tải xong. | FR-070, US-048, REQ-M01-21, CMP-06 |
| REQ-U04-17 | Ubiquitous | Thứ tự lớp SHALL là: ảnh → cảnh báo cháy/tối → overlay mask → lớp công cụ (tay nắm, con trỏ cọ) → nhãn so sánh/thanh chia; lớp công cụ và nhãn SHALL không bị ảnh hưởng bởi overlay. | CMP-06, CMP-07 |
| REQ-U04-18 | Ubiquitous | `CanvasToolHost` SHALL cho phép đúng một công cụ hoạt động tại một thời điểm; SHALL chuyển sự kiện con trỏ sang tọa độ chuẩn hóa của khung hiển thị V (∈ [0,1]²) với sai số ≤ 0,5 px ảnh ở mọi zoom/DPR và cung cấp hàm ngược để vẽ tay nắm; WHILE giữ `Space`, sự kiện SHALL đi tới pan thay vì công cụ. | IMP-UI-003, REQ-P10-15 |
| REQ-U04-19 | Optional | WHERE công cụ hoạt động khai báo `wantsUncropped` (công cụ Crop), canvas SHALL hiển thị toàn khung trước crop (khung P của P10) với vùng ngoài crop làm tối 60 % cho tới khi thoát công cụ. | FR-057, IMP-UI-009 |
| REQ-U04-20 | Unwanted | IF core phát `dev://degraded{reason:'gpu_lost'}` hoặc không có khung mới trong > 1 s sau yêu cầu THEN canvas SHALL giữ khung cuối, hiển thị chỉ báo "Đang tải…" (`aria-live`) không chặn, và SHALL không hiển thị khung trống/đen. | NFR-033, REQ-P11-21, Constitution 12.1 |
| REQ-U04-21 | Ubiquitous | Canvas SHALL có `role="img"` với `aria-label` theo locale mô tả trạng thái ("Ảnh đang chỉnh, 100 %, chia đôi trước/sau"); thanh chia SHALL là `role="separator"` có `aria-valuenow` và focus được; mọi thao tác zoom/pan/so sánh SHALL có tương đương bàn phím; WHILE `prefers-reduced-motion`, chuyển zoom SHALL không có hoạt ảnh. | NFR-051, NFR-054, Constitution 11 |
| REQ-U04-22 | Ubiquitous | Mọi control của spec (nút zoom, menu zoom, nút/menu so sánh, chọn `base`, thanh chia, nút cảnh báo cháy) SHALL có `ToolKey` 4 trường (DEC-007/DEC-010) và mọi phím tắt SHALL đăng ký qua `ShortcutRegistry` U01, không kích hoạt khi focus ở ô nhập/IME: dùng lại hành động U01 `view.before_after` (`Backslash`, `global`), `view.zoom_toggle` (`KeyZ`, `global`), `view.clipping` (`KeyJ`, `edit`); hành động mới của U04 ở phạm vi `edit`, `retouch`, `effects` (§6); `Space` và phím mũi tên là phím cục bộ của canvas (chỉ khi canvas có focus), không đăng ký toàn cục. | Constitution 6.1, REQ-U01-10, REQ-U01-11 |
| REQ-U04-23 | Ubiquitous | Chi phí luồng UI của canvas SHALL ≤ 6 ms p95 từ khi nhận khung tới khi present (upload texture + vẽ lớp) ở preview fit-screen 24MP để không vượt phần ngân sách UI của NFR-004 (Tier B 33 ms). | NFR-004, DEC-023, REQ-U03-05 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U04-01** (REQ-U04-01) — Given mock `FrameSource` gửi `gen` 10, 12, 11 (đảo thứ tự) và 1 khung của session khác, When render 3 khung hình, Then chỉ `gen` 12 hiển thị, khung session khác bị bỏ, không có khung `gen` 11 xuất hiện sau 12.
  - Kiểm chứng: TC-UNIT-VIEW-001
- **AC-U04-02** (REQ-U04-02) — Given ảnh 6000×4000, DPR 1,5, When zoom 100 %, Then 1 pixel ảnh = 1 pixel thiết bị (so `readPixels` mẫu kiểm cờ ô 1 px: không pha trộn), canvas backing = CSS×1,5; tương tự 200 % = 2×2 pixel thiết bị mỗi pixel ảnh (nearest khi ≥ 100 %).
  - Kiểm chứng: TC-UNIT-VIEW-002, TC-E2E-VIEW-001
- **AC-U04-03** (REQ-U04-03, -04) — Given Fit và con trỏ tại mắt (điểm ảnh p), When nhấn `Z`, Then zoom 100 % và p nằm dưới con trỏ (lệch ≤ 1 px CSS), biến đổi xuất hiện ở khung hình kế tiếp (trước khi có khung core); `Z` lần nữa → Fit; `Ctrl+1`/`Ctrl+0` cho kết quả tương ứng; `Ctrl++` ×3 từ 100 % → 200 %, 300 %, 400 % (bảng bậc trong contract).
  - Kiểm chứng: TC-UNIT-VIEW-003, TC-E2E-VIEW-002
- **AC-U04-04** (REQ-U04-05, -06) — Given ảnh 61MP Tier B, When zoom 100 % vào mắt rồi pan liên tục 5 s (script), Then tile L0 đầu tiên ≤ 200 ms p95 (30 lần), không khung nào có ô đen, thời gian khung p5 ≤ 18 ms (≥ 55 FPS), số `dev_set_viewport` ≤ số khung hình và lời gọi cuối `quality:'settled'` sau 120 ms dừng.
  - Kiểm chứng: TC-PERF-VIEW-001, TC-PERF-PYR-002, TC-UNIT-VIEW-004
- **AC-U04-05** (REQ-U04-07) — Given zoom 200 %, When kéo ảnh ra xa mép, Then dừng khi còn 25 % ảnh thấy; `→` pan 10 % khung, `Shift+→` 50 %; ở Fit kéo không pan.
  - Kiểm chứng: TC-UNIT-VIEW-005
- **AC-U04-06** (REQ-U04-08, -13) — Given ảnh đã chỉnh, rảnh 1 s (khung Trước đã chuẩn bị), When giữ `\`, Then nhãn "Gốc" và khung Trước hiển thị ≤ 100 ms p95 (50 lần), nhả → "Đã chỉnh" ≤ 16 ms; mock IPC ghi 0 `dev_set_params`, History không đổi; Given vừa kéo slider (khung Trước vẫn hợp lệ vì geometry không đổi), When giữ `\`, Then vẫn ≤ 100 ms.
  - Kiểm chứng: TC-UNIT-VIEW-006, TC-PERF-VIEW-002, TC-E2E-022
- **AC-U04-07** (REQ-U04-09, -10) — Given chế độ chia đôi dọc tại 50 % ở zoom 100 %, When chụp `readPixels`, Then cột bên trái thanh chia khớp từng pixel với khung Trước toàn màn hình và bên phải khớp khung Đã chỉnh (0 pixel lệch); kéo thanh chia 2 s → ≥ 55 FPS, 0 yêu cầu render core; `→` khi thanh chia focus dịch 1 %, Shift 10 %; `Shift+Y` → ngang.
  - Kiểm chứng: TC-UNIT-VIEW-007, TC-E2E-VIEW-003
- **AC-U04-08** (REQ-U04-11) — Given chế độ cạnh nhau, When zoom 100 % và pan khung phải, Then khung trái cùng zoom và cùng điểm ảnh ở tâm (lệch ≤ 1 px ảnh).
  - Kiểm chứng: TC-UNIT-VIEW-008
- **AC-U04-09** (REQ-U04-12) — Given ảnh RAW đã crop 4:5, xoay 3° và chỉnh tone/HSL, When chia đôi với `base:'original'`, Then nửa Trước có cùng crop/xoay (biên khớp ≤ 1 px) nhưng tone/HSL mặc định (so golden render params default + geometry hiện tại, ΔE00 p95 ≤ 0,5); Given module Retouch có làm mịn da 40, When `base:'pre_retouch'`, Then nửa Trước = develop hiện tại không retouch (ΔE00 p95 ≤ 0,5 so render tham chiếu).
  - Kiểm chứng: TC-GOLD-VIEW-001, TC-INT-VIEW-001
- **AC-U04-10** (REQ-U04-14) — Given ảnh A ở chia đôi 30 % ngang, When chuyển ảnh B rồi quay về A, Then A vẫn chia đôi 30 % ngang; mock IPC: 0 `dev_set_params`; sidecar của A không đổi byte.
  - Kiểm chứng: TC-UNIT-VIEW-009
- **AC-U04-11** (REQ-U04-15) — Given khung có 120 pixel (255,200,10) và 80 pixel (0,0,0), When nhấn `J`, Then đúng 120 pixel phủ đỏ có sọc và 80 pixel phủ xanh có chấm (đếm từ `readPixels` theo mặt nạ), xuất hiện ≤ 1 khung hình; export cùng params byte-identical bật/tắt overlay.
  - Kiểm chứng: TC-UNIT-VIEW-010, TC-INT-VIEW-002
- **AC-U04-12** (REQ-U04-16, -17) — Given mask radial đã biết α và M01 đặt `red`, When zoom 37 %, 100 %, 200 % và pan, Then overlay thẳng hàng với ảnh ≤ 1 px CSS (so mép mask với mép đối tượng mẫu), độ phủ = 0,5·α (± 1/255); chế độ `bw` cho xám = round(255·α) ± 1; tay nắm radial vẽ trên overlay; khi `paramsVersion` tăng, overlay mới thay ≤ 1 khung hình sau khi tải.
  - Kiểm chứng: TC-UNIT-VIEW-011, TC-INT-VIEW-003, TC-E2E-VIEW-004, TC-E2E-011
- **AC-U04-13** (REQ-U04-18) — Given công cụ giả ghi tọa độ, When click tại 50 điểm ngẫu nhiên ở zoom Fit/100 %/200 % × DPR 1/1,5/2 (cả khi đã pan), Then `toImage(toCss(u,v))` lệch ≤ 0,5 px ảnh; giữ `Space` + kéo → pan, công cụ không nhận sự kiện; kích hoạt công cụ thứ hai → công cụ trước nhận `deactivate`.
  - Kiểm chứng: TC-UNIT-VIEW-012
- **AC-U04-14** (REQ-U04-19) — Given công cụ Crop (U03) bật trên ảnh đã crop, When công cụ hoạt động, Then canvas hiển thị toàn khung P, vùng ngoài crop tối 60 %; thoát công cụ → về khung đã crop.
  - Kiểm chứng: TC-UNIT-VIEW-013
- **AC-U04-15** (REQ-U04-20) — Given mock phát `dev://degraded{reason:'gpu_lost'}` và ngừng gửi khung 3 s, When quan sát, Then khung cuối vẫn hiển thị, chỉ báo "Đang tải…" có `aria-live="polite"`, không frame đen; khung mới đến → chỉ báo biến mất.
  - Kiểm chứng: TC-UNIT-VIEW-014, TC-E2E-012
- **AC-U04-16** (REQ-U04-21, -22) — Given module Chỉnh sửa vi/en, When axe-core + duyệt bàn phím, Then canvas có `aria-label` đúng trạng thái, thanh chia là `separator` focus được, 0 vi phạm serious/critical; `require-help-key` + `i18n-check` xanh cho `view.zoom.*`, `view.compare.*`, `view.clipping.warning`; khi focus ô nhập số, `\`, `Z`, `J`, `Y` không kích hoạt.
  - Kiểm chứng: TC-UNIT-VIEW-015, TC-E2E-021, TC-E2E-013
- **AC-U04-17** (REQ-U04-23) — Given khung 24MP fit-screen (khung hiển thị ~2560×1440 RGBA8) trên Tier B, When nhận 300 khung liên tiếp, Then thời gian nhận → present p95 ≤ 6 ms trên luồng UI.
  - Kiểm chứng: TC-PERF-VIEW-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Giữ `\` → khung Trước | ≤ 100 ms p95 (đã chuẩn bị); ≤ 300 ms p95 khi chưa chuẩn bị | timestamp keydown → present | TC-PERF-VIEW-002 |
| Pan/zoom/kéo thanh chia | ≥ 55 FPS (p5 khung ≤ 18 ms) | rAF trace, PresentMon | TC-PERF-VIEW-001 |
| Tile L0 đầu tiên sau zoom 100 % | ≤ 200 ms p95 Tier B | trace | TC-PERF-VIEW-001, TC-PERF-PYR-002 |
| Nhận khung → present (luồng UI) | ≤ 6 ms p95 | `performance.mark` | TC-PERF-VIEW-003 |
| Bật/tắt overlay cháy | ≤ 1 khung hình | rAF | TC-UNIT-VIEW-010 |
| VRAM thêm cho khung Trước | ≤ 1 khung hiển thị + tile thấy (≤ 64 MB ở 2560×1440 + 12 tile) | `dev_memory_stats` (P11) | TC-PERF-VIEW-004 |
| Độ chính xác màu khung Trước | ΔE00 p95 ≤ 0,5 so render tham chiếu params tương ứng | golden | TC-GOLD-VIEW-001 |
| Thẳng hàng overlay mask | ≤ 1 px CSS | E2E đo mép | TC-E2E-VIEW-004 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Tool-leaf có sẵn:** `view.compare.before_after` (cũng là tool-leaf của giữ `\`, theo `shortcuts.default.json` U01), `view.zoom.fit`, `view.clipping.warning`.
- **Tool-leaf của P11 (P11 định nghĩa nội dung; chưa task P11 nào thêm vào `locales/*.json` ⇒ T-U04-04 thêm):** `view.zoom.{fill,actual,double,in,out}`.
- **Tool-leaf mới** (4 trường, DEC-007/DEC-010): `view.compare.split` (phím `Y`), `view.compare.side_by_side`, `view.compare.divider`, `view.compare.orientation` (`Shift+Y`), `view.compare.base` (Gốc / Trước retouch), `view.zoom.menu`. (Bỏ `view.compare.peek` — giữ `\` dùng `view.compare.before_after` của U01.)
- **Chuỗi thường mới:** `view.compare.label.{before,after,before_retouch}`, `view.canvas.aria` (ICU: `{zoom}`, `{mode}`), `view.canvas.loading`, `view.compare.mode.{off,split,side_by_side}`.
- **Phím tắt** (đăng ký qua `ShortcutRegistry` U01; mã theo `KeyboardEvent.code`): có sẵn ở U01 — `view.before_after` `Backslash` giữ = xem Trước (`global`), `view.zoom_toggle` `KeyZ` Fit↔100 % (`global`), `view.clipping` `KeyJ` cảnh báo cháy/tối (`edit`; ở `retouch`/`effects` dùng nút); mới của U04 (phạm vi `edit`/`retouch`/`effects`) — `view.compare_split` `KeyY`, `view.compare_orientation` `Shift+KeyY`, `view.zoom_fit` `Ctrl+Digit0`, `view.zoom_actual` `Ctrl+Digit1`, `view.zoom_in` `Ctrl+Equal`, `view.zoom_out` `Ctrl+Minus` (đã đối chiếu `shortcuts.default.json` U01, M01 `K/M/O/Ctrl+I/[ ]`, U03 `W/Shift+C`: không trùng); cục bộ canvas — `Space` (giữ) pan, phím mũi tên pan; `O` thuộc M01 (canvas chỉ hiển thị).
- **Hướng dẫn:** `guide_anchor` của mọi tool-leaf mới = `03-chinh-sua-co-ban#che-do-su-dung` (anchor có thật, như các key `view.*` hiện có); anchor chuyên biệt `03-chinh-sua-co-ban#truoc-sau-va-phong-to` và dòng trong `11-phim-tat#bang-phim-tat` là đề xuất cho Content/U06 — chỉ đổi `guide_anchor` khi anchor đã tồn tại.
- **Văn phong:** nhãn "Gốc" / "Đã chỉnh" (vi), "Before" / "After" (en); `base:'pre_retouch'` → "Trước retouch".
- **A11y:** REQ-U04-21; cảnh báo cháy dùng họa tiết (không chỉ màu); nhãn so sánh tương phản ≥ 4,5:1 trên mọi nền (nền bán trong suốt `--bg-elevated`).
- **Rào chắn thẩm mỹ:** hỗ trợ Hiến chương 7.3 (trước/sau cho mọi retouch qua `base:'pre_retouch'`).

## 7. Dữ liệu & hợp đồng
- `contracts/view_types.ts` — `ViewTransform`, `ZoomPreset`, `ZOOM_STEPS`, `CompareState`, `CompareBase`, `ImageCanvasApi`, `CanvasToolHost`, `CanvasLayer`.
- `contracts/ipc-view.md` — dùng `dev_set_viewport` (P11), **mở rộng cộng thêm** `dev_compare_set{sessionId, mode:'off'|'prepare'|'show', base}` (thay chữ ký 05_API_CONTRACTS `mode:'off'|'before'|'split', splitAt` — DEC-100, Q-U04-01), command mới `geom_view_map` (U04 sở hữu, tính từ `GeomMap` P10) và trường cộng thêm `variant:'after'|'before'`, `roi?` trong `dev://preview-frame` (sửa `events.md` F04 qua CHG cộng thêm ở T-U04-06); dùng `mask_get_overlay`/`literaw://mask/…` (M01).
- `contracts/canvas-layers.md` — thứ tự lớp, shader overlay cháy/tối và mask, luật đổi tọa độ CSS ↔ V ↔ ảnh.
- Không ghi sidecar; trạng thái so sánh lưu trong bộ nhớ phiên theo `imageId`.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** F02 (sink đã chốt ADR-012/DEC-175), F04 (`events.md`: CHG cộng thêm `variant`/`roi`), P11 (`dev_set_viewport`, tile, `dev://preview-frame`), P02 (render khung Trước như một generation riêng, cache), P10 (`GeomMap` để giữ geometry và khung P cho crop), M01 (α, chế độ overlay), U01 (thanh trạng thái, phím tắt), U03 (tiêu thụ `CanvasToolHost`, histogram gọi `toggleClipping`).
- **Rủi ro:** render khung Trước làm tăng tải GPU và VRAM (RISK-008) → chỉ chuẩn bị khi rảnh, ưu tiên thấp, 1 khung + tile thấy; Tier C chỉ render khi người dùng giữ `\` (≤ 300 ms).
- **Rủi ro:** Mode sink F02 (ADR-012/DEC-175: Mode B SharedBuffer trên Windows, C3 `Channel` thô làm fallback/Linux dev) ảnh hưởng chi phí upload texture (RISK-002) → REQ-U04-23 đo sớm với cả hai mode (T-U04-01).
- **Rủi ro:** WebGL2 trên WebView2 bị mất context → khôi phục bằng `webglcontextrestored`, vẽ lại từ khung cuối giữ ở `ImageBitmap`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-U04-01 — `05_API_CONTRACTS §5` định nghĩa `dev_compare_set{mode:'off'|'before'|'split', splitAt?}` (core ghép chia đôi). Spec đề xuất core chỉ render khung Trước (`mode:'off'|'prepare'|'show'`, `base`) và UI ghép (thanh chia không cần render lại); thêm `variant` vào `dev://preview-frame`. Cần cập nhật API theo thủ tục contract. — Tech Lead — S4 → **Chốt 2026-12-22 (CHG-0033):** theo DEC-100 — `dev_compare_set{sessionId, mode:'off'|'prepare'|'show', base:'original'|'pre_retouch'}`, core chỉ render khung Trước, UI ghép chia đôi/thanh chia. `dev://preview-frame` (F04 `events.md`, Approved) chưa có `variant` và chưa có vùng ảnh của khung ⇒ T-U04-06 tạo CHG cộng thêm F04 cho `variant` (mặc định `after`) và `roi?` (vùng khung V ở L0; vắng = toàn ảnh), chờ duyệt rồi mới sửa `events.md`/`events.rs`. 05_API_CONTRACTS §5 cập nhật ở đợt sync tài liệu.
- [x] Q-U04-02 — Ranh giới overlay mask (M01 Q10 vs spec map "U04: mask overlay"). Đề xuất: M01 sở hữu dữ liệu α, chế độ, nút và phím `O`; U04 sở hữu ghép lên canvas, thẳng hàng và hiệu năng. Đề xuất DEC. — PM + UX Lead — S4 → **Chốt 2026-12-22 (CHG-0033):** theo đề xuất — đã là DEC-100 và M01 Q10 (CHG-0028): M01 sở hữu α R8 (`literaw://mask/…`), chế độ, nút và phím `O`; U04 sở hữu ghép lên canvas, thẳng hàng, hiệu năng. Không cần DEC mới.
- [x] Q-U04-03 — "Trước" nghĩa là gì: mặc định nguồn (spec, giữ geometry), trạng thái lúc mở ảnh, hay snapshot người dùng chọn (Lightroom cho chọn)? Spec chọn mặc định nguồn + `pre_retouch` ở Retouch; chọn snapshot làm "Trước" hoãn v1.x. — UX Lead + PM — S4 → **Chốt 2026-12-22 (CHG-0033):** theo spec — "Trước" = `defaults_for(loại nguồn)` ⊕ section `geometry` hiện tại (`base:'original'`); ở Retouch thêm `base:'pre_retouch'` (tham số hiện tại, `retouch`/`heal` về mặc định). Snapshot làm "Trước" hoãn v1.x.
- [x] Q-U04-04 — "Vị trí lưu theo ảnh" (01_UX §2.3): spec chỉ nhớ trong phiên; lưu bền (sidecar `view` hay `index.db` U02) cần quyết định — sidecar là dữ liệu chỉnh sửa, không nên chứa trạng thái xem. — Tech Lead + UX Lead — S4 → **Chốt 2026-12-22 (CHG-0033):** phương án thận trọng — 1.0 chỉ nhớ trong phiên theo `imageId` (REQ-U04-14); không ghi sidecar (dữ liệu chỉnh sửa, Hiến chương 2) và không thêm cột `index.db` (U02 Approved). Lưu bền xem lại ở v1.x qua CHG U02 nếu UX cần.
- [x] Q-U04-05 — FR-028 ghi "Phím \ bật tắt" (toggle) còn 01_UX/US-020 ghi "nhấn giữ". Spec: giữ = xem tạm; bật/tắt bền qua `Y`/nút. Đề xuất DEC. — UX Lead — S4 → **Chốt 2026-12-22 (CHG-0033):** theo DEC-100 — giữ `\` = xem nhanh (khớp 01_UX/US-020 và U01 `view.before_after`); bật/tắt bền bằng `Y`/nút. Chữ "bật tắt" ở FR-028 sửa ở đợt sync tài liệu.
- [x] Q-U04-06 — Ngưỡng cảnh báo cháy theo khung hiển thị 8-bit (0/255) vs FR-027 "≥ 99 %/≤ 1 %" (xem Q-U03-08); cần định nghĩa chung với U03. — Imaging Lead + QA — S4 → **Chốt 2026-12-22 (CHG-0033):** theo DEC-099 và Q-U03-08 (CHG-0022) — định nghĩa chung trên khung hiển thị 8-bit: cháy sáng = ≥ 1 kênh = 255, mất tối = mọi kênh = 0 (nằm trong ngưỡng "≥ 99 %/≤ 1 %" của FR-027).
- [x] Q-U04-07 — Độ phủ overlay đỏ: 02_DESIGN `--mask-overlay` 45 % vs M01 REQ-M01-21 0,5·α. Spec theo M01 (0,5); sửa token design system. — UX Lead — S4 → **Chốt 2026-12-22 (CHG-0033):** theo spec — độ phủ `red` = 0,5·α (REQ-M01-21, M01 Approved); token `--mask-overlay` 45 % trong 02_DESIGN_SYSTEM sửa thành 50 % ở đợt sync tài liệu.
- [x] Q-U04-08 — Chế độ cạnh nhau tăng gấp đôi số tile khi zoom 100 % (2 viewport) — P11 chỉ có 1 viewport/session. Đề xuất: ở cạnh nhau, khung Trước dùng cùng tile grid (cùng vùng ảnh) nên chỉ cần 1 viewport + variant; P11 xác nhận. — GPU Engineer — S4 → **Chốt 2026-12-22 (CHG-0033):** theo đề xuất — 1 viewport/session: ở cạnh nhau hai khung dùng cùng `ViewTransform`, `dev_set_viewport` gửi vùng ảnh và `canvasPx` của **một** khung (nửa vùng làm việc); khung Trước là generation riêng (`variant:'before'`) trên cùng lưới tile nên không cần viewport thứ hai, không đổi P11; VRAM thêm trong ngân sách §5 (≤ 64 MB). Giữ cờ `compare-side-by-side` (plan §5) làm đường lùi.
