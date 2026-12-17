---
id: SPEC-U08
title: Hàng loạt — chép/dán/đồng bộ thiết lập, tự đồng bộ, nhóm theo người (face embedding cục bộ), hàng đợi xuất hàng loạt
status: Draft
version: 0.1
owner: Tech Lead (A) · Frontend/UX Engineer (R — UI hàng loạt, hàng đợi) · Core Rust (R — sync, hàng đợi) · AI/Retouch Engineer (R — nhóm theo người) · Legal (C — dữ liệu sinh trắc) · QA (C)
refs:
  fr: [FR-133, FR-134, FR-135, FR-136, FR-137, FR-138, FR-139, FR-147]
  us: [US-077, US-078, US-079, US-080, US-081, US-082]
  nfr: [NFR-004, NFR-006, NFR-012, NFR-013, NFR-016, NFR-029, NFR-046, NFR-048, NFR-049, NFR-051, NFR-057]
  adr: [ADR-006, ADR-007]
---
# SPEC-U08 — Hàng loạt: chép/dán/đồng bộ, nhóm theo người, hàng đợi xuất

> Nguồn: `docs/03-requirements/01_SRS_FUNCTIONAL.md` (Batch / Sync / Group FR-133…139, FR-147), `docs/02-ba/03_USER_STORIES.md` (US-077…082), `02_PERSONAS_JOURNEYS.md` (hành trình cưới/kỷ yếu/ảnh viện), `docs/05-ux/01_UX_PRINCIPLES_IA.md` (SCR-07, §6 phím `Ctrl+Shift+C/V/S`), `user-guide/vi/10-xu-ly-hang-loat-va-xuat-anh.md`, `docs/07-engineering/05_API_CONTRACTS.md` §10, BR-017 (`04_USE_CASES_BUSINESS_RULES.md`). Hiến chương Điều 1, 2, 3, 5, 6, 7.1, 7.4, 8.3, 11, 12.1. Nền tảng: SPEC-P05 (WB/exposure resolve, auto WB), SPEC-P13 (sidecar, History, ghi nguyên tử), SPEC-L01 (nhóm tham số, overlay), SPEC-R06 (`limit(source='sync')`), SPEC-R05 (xác nhận liquify), SPEC-P12 (lõi job xuất), SPEC-M02 (license gate, VRAM, cache AI), SPEC-M03 (`FaceSet`), SPEC-U02 (chọn nhiều, thumbnail), SPEC-F04 (khung job). Quyết định áp dụng: DEC-011, DEC-030, DEC-044, DEC-049, DEC-050, DEC-085, DEC-091; quyết định mới đề xuất DEC-105…DEC-110, DEC-150 (§9).

## 1. Bối cảnh & mục tiêu
Wedding photographer (P2) chỉnh 300–800 ảnh/buổi; retoucher ảnh viện (P1) giao album kỷ yếu theo từng người. Họ cần (1) chép thiết lập từ một ảnh sang hàng trăm ảnh **chọn lọc theo nhóm** (không làm hỏng crop/mask riêng), xong < 3 s cho 200 ảnh; (2) **tự đồng bộ** khi kéo slider trên ảnh chủ mà không làm chậm preview; (3) **gom ảnh theo người** để mỗi người một thiết lập/mức retouch — chạy 100 % cục bộ, dữ liệu khuôn mặt không rời máy; (4) **hàng đợi nền** cho xuất và tác vụ hàng loạt: tạm dừng/tiếp tục/hủy < 2 s, sống sót qua crash, không khóa giao diện. Mọi thao tác hàng loạt hoàn tác được và tôn trọng rào chắn thẩm mỹ.

## 2. Phạm vi
- Trong phạm vi:
  - **Chép / Dán thiết lập** (FR-133): hộp thoại chọn nhóm (`contracts/copy-groups.md`), bộ nhớ tạm thiết lập trong ứng dụng, dán vào 1…N ảnh, "Dán như lần trước" không hỏi lại.
  - **Đồng bộ** ảnh chủ → N ảnh (FR-134): cùng bộ nhóm; ghi sidecar hàng loạt; một entry History mỗi ảnh đích; **hoàn tác cả lô** bằng `batchId`.
  - **Tự đồng bộ** (FR-135): khi bật và chọn > 1 ảnh, thay đổi tham số trên ảnh chủ lan sang các ảnh còn lại ở nền.
  - **Rào chắn khi đồng bộ**: mọi giá trị retouch đi qua `GuardrailEngine::limit(source='sync')` theo ngữ cảnh ảnh đích (DEC-085); lớp liquify không bao giờ tự áp (REQ-R05-11).
  - **Nhóm theo người** (FR-137, Should, sau cờ `batch-face-group`): embedding khuôn mặt cục bộ, gom cụm tất định, xem/đổi tên/gộp/tách nhóm, áp preset/đồng bộ theo nhóm; kho dữ liệu khuôn mặt mã hóa, xóa được (NFR-049, BR-017).
  - **Retouch hàng loạt theo nhóm** (FR-138, Should): đồng bộ nhóm `retouch` (mức mịn da/khuyết điểm/tông da/mắt-răng-môi tự động) với hệ số Amount riêng từng nhóm người; liquify chỉ khi người dùng xác nhận.
  - **Khớp phơi sáng/WB theo ảnh tham chiếu** (FR-136, Should, v1; DEC-150): chọn ảnh tham chiếu trong tập đang chọn; đo độ sáng L* và trung tính trên ảnh render scene-referred tuyến tính; giải `exposure.ev` và `wb.temp_k`/`wb.tint` tuyệt đối cho từng ảnh đích; ghi qua cùng đường sync/History/hoàn tác lô như DEC-106 (một entry History mỗi ảnh, `batchId`); tất định; ảnh không giải được bị bỏ qua và báo.
  - **Hàng đợi tác vụ** (FR-139, FR-147): `JobQueue` bền cho job `export.batch` (lõi của P12) và `batch.sync`/`batch.face_group`; danh sách, sắp xếp lại, tạm dừng/tiếp tục/hủy, tiếp tục sau crash; màn hình SCR-07 "Xuất & Hàng loạt" + chỉ báo jobs ở thanh trạng thái U01.
  - Phím tắt `Ctrl+Shift+C` (Chép), `Ctrl+Shift+V` (Dán), `Ctrl+Shift+S` (Đồng bộ), `Ctrl+Alt+Shift+S` (bật/tắt Tự đồng bộ — đề xuất) qua `ShortcutRegistry` U01.
- **Ngoài phạm vi (Out of scope):**
  - Khớp màu/tone ngoài phơi sáng + WB (đường cong, HSL, grading), khớp theo vùng/mask, khớp tự động theo cảnh/ngữ nghĩa, model ML mới cho việc khớp (REQ-U08-28…31 chỉ dùng số học trên ảnh render + auto WB của P05).
  - Lõi job xuất, encoder, hộp thoại xuất, đặt tên, metadata (P12 — DEC-050). U08 chỉ xếp hàng/điều phối job P12.
  - Đồng bộ thao tác heal/clone/remove (`heal.ops[]`) và mask cọ theo pixel giữa các ảnh (vị trí phụ thuộc ảnh) — không đồng bộ ở 1.0.
  - Đồng bộ tông da nhiều người theo tham chiếu nhóm (R03 §2 "多人肤色统一") — v1.x.
  - Nhận dạng danh tính (gán tên thật tự động, tìm người qua nhiều thư mục/thư viện, so với ảnh ngoài), đồng bộ dữ liệu khuôn mặt giữa máy.
  - Quét bụi cảm biến hàng loạt (FR-077), bản sao ảo (FR-154), áp preset hàng loạt khác với "đồng bộ từ preset" (L01 cung cấp `preset_apply`; U08 chỉ gọi lặp).
  - Màn hình Cài đặt hiệu năng/luồng (U09).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U08-01 | Event | WHEN người dùng chọn "Chép thiết lập" (`Ctrl+Shift+C`, menu, chuột phải) trên một ảnh, hệ thống SHALL mở hộp thoại chọn nhóm theo `contracts/copy-groups.md` với mặc định đã tích (lần đầu: theo bảng; sau đó: lựa chọn gần nhất) và, khi xác nhận, SHALL lưu bản chụp giá trị **tuyệt đối** của các path thuộc nhóm đã chọn vào bộ nhớ tạm thiết lập của ứng dụng (không dùng clipboard hệ điều hành). | FR-133, US-077, DEC-105 |
| REQ-U08-02 | Ubiquitous | Nhóm `crop`, `masks`, `retouch`, `liquify` SHALL mặc định **không chọn**; nhóm `heal` và mọi path lớp `never` của L01 ngoài `crop`/`masks` SHALL không xuất hiện trong hộp thoại; dán SHALL không làm thay đổi bất kỳ path nào ngoài nhóm đã chọn (bit-identical). | FR-133 (AC "không thay đổi crop nếu không chọn"), REQ-L01-03, REQ-L01-09 |
| REQ-U08-03 | Event | WHEN người dùng dán (`Ctrl+Shift+V`) vào tập ảnh đang chọn, hệ thống SHALL áp bản chụp lên từng ảnh đích bằng một patch `source = 'sync'` qua ParamStore/sidecar, tạo **một** entry History `common.history.paste_settings` mỗi ảnh, gắn cùng `batchId`, và với 1 ảnh đang mở SHALL bắt đầu cập nhật preview ≤ 100 ms. | FR-133, REQ-P13-09, DEC-105 |
| REQ-U08-04 | Event | WHEN người dùng chọn "Đồng bộ…" (`Ctrl+Shift+S`) với ảnh chủ (ảnh đang hoạt động) và ≥ 1 ảnh khác đang chọn, hệ thống SHALL mở hộp thoại nhóm như REQ-U08-01 rồi chạy job `batch.sync` áp thiết lập ảnh chủ lên mọi ảnh còn lại; với 200 ảnh đích, ghi sidecar SHALL hoàn tất < 3 s (Tier B, SSD), thumbnail "đã chỉnh" cập nhật ở nền không tính vào ngân sách. | FR-134, US-077, NFR-013 |
| REQ-U08-05 | Ubiquitous | Mọi ghi sidecar hàng loạt SHALL nguyên tử theo từng tệp (P13), độc lập giữa các ảnh: lỗi một ảnh (khóa, chỉ đọc, sidecar bản mới hơn) SHALL được ghi vào báo cáo `SyncReport{ok, skipped[], failed[]}` và SHALL không dừng các ảnh khác; ảnh gốc SHALL không bao giờ bị ghi. | NFR-029, Hiến chương 2.1–2.3, FR-009 |
| REQ-U08-06 | Event | WHEN người dùng chọn "Hoàn tác đồng bộ" (toast sau khi xong, hoặc `Ctrl+Z` khi tiêu điểm ở Thư viện và thao tác cuối là lô), hệ thống SHALL khôi phục tham số trước lô cho mọi ảnh của `batchId` (trừ ảnh đã chỉnh tiếp sau lô — giữ nguyên và báo) trong cùng ngân sách < 3 s / 200 ảnh. | Hiến chương 2.3, FR-150, DEC-106 |
| REQ-U08-07 | Ubiquitous | Khi đồng bộ nhóm `retouch`, giá trị cho mỗi ảnh đích SHALL đi qua `GuardrailEngine::limit(source='sync', ctx = ngữ cảnh ảnh đích)` và báo cáo kẹp (`LimitReport`) SHALL hiển thị gộp trong `SyncReport`; giá trị đã kẹp SHALL không vượt trần ngữ cảnh. | DEC-085, Hiến chương 7.1, FR-138 |
| REQ-U08-08 | Unwanted | IF nhóm `liquify` được chọn khi dán/đồng bộ THEN hệ thống SHALL hiển thị bước xác nhận liệt kê số ảnh/mặt bị đổi dáng và SHALL chỉ áp lớp liquify sau khi người dùng xác nhận rõ ràng; lớp liquify SHALL gắn với mặt đích qua ghép `faceId` của M03 và ảnh không ghép được mặt SHALL bị bỏ qua (báo trong `SyncReport`). | REQ-R05-11, Hiến chương 7.4, DEC-106 |
| REQ-U08-09 | State | WHILE "Tự đồng bộ" bật và có > 1 ảnh đang chọn, mỗi thay đổi tham số người dùng trên ảnh chủ SHALL được lan (giá trị tuyệt đối của các path vừa đổi, lọc theo nhóm đang bật) sang các ảnh còn lại sau debounce 300 ms bằng job nền ưu tiên thấp; preview ảnh chủ SHALL giữ p95 ≤ 33 ms Tier B (không tăng > 2 ms so với khi tắt). | FR-135, US-078, NFR-004, DEC-107 |
| REQ-U08-10 | Ubiquitous | Trạng thái Tự đồng bộ SHALL hiển thị rõ (công tắc sáng + nhãn "Tự đồng bộ: N ảnh" ở thanh công cụ và thanh trạng thái), SHALL tự tắt khi bỏ chọn còn ≤ 1 ảnh hoặc đổi thư mục, và SHALL không lan Undo/Redo, crop, mask, heal, liquify. | FR-135, Hiến chương 6, DEC-107 |
| REQ-U08-11 | Ubiquitous | Bộ chọn ảnh chủ SHALL là ảnh đang hoạt động (viền nổi bật, không chỉ dựa màu) và người dùng SHALL đổi được ảnh chủ trong tập chọn bằng chuột hoặc phím mà không mất lựa chọn. | FR-134, NFR-051 |
| REQ-U08-12 | Optional | WHERE cờ `batch-face-group` bật và model embedding khuôn mặt có trạng thái `ready` qua license gate M02, hệ thống SHALL cung cấp "Nhóm theo người" cho tập ảnh đang chọn/thư mục; WHERE không thỏa, mục này SHALL ẩn (không có nút chết) và mọi chức năng khác của U08 SHALL hoạt động bình thường. | FR-137, Hiến chương 8.3, RISK-004, DEC-108 |
| REQ-U08-13 | Event | WHEN người dùng chạy "Nhóm theo người" lần đầu trên một thư mục, hệ thống SHALL hiển thị hộp thoại đồng ý nêu rõ: dữ liệu đặc trưng khuôn mặt sẽ được tính và lưu **chỉ trên máy**, mục đích, cách xóa; chỉ khi người dùng đồng ý SHALL tính embedding; từ chối SHALL không tính và không lưu gì. | NFR-049, BR-017, RISK-013, BLK-011, DEC-108 |
| REQ-U08-14 | Ubiquitous | Embedding và ảnh cắt khuôn mặt SHALL chỉ lưu trong kho cục bộ `%LOCALAPPDATA%\LiteRAW\faces\faces.db` mã hóa bằng DPAPI (phạm vi người dùng Windows); SHALL không ghi vào sidecar, tệp xuất, preset, log, gói chẩn đoán, crash report hay telemetry; SHALL không gửi qua mạng. | NFR-049, NFR-048, Hiến chương 1.3–1.4, REQ-M03-11, DEC-108 |
| REQ-U08-15 | Event | WHEN người dùng chọn "Xóa dữ liệu khuôn mặt" (của thư mục hoặc toàn bộ) hoặc gỡ thư mục khỏi thư viện, hệ thống SHALL xóa embedding, ảnh cắt và nhãn nhóm liên quan ≤ 2 s và báo số mục đã xóa; nhãn nhóm đã dùng để áp thiết lập SHALL không còn trong sidecar (thiết lập đã áp vẫn giữ). | NFR-049, BR-017 |
| REQ-U08-16 | Ubiquitous | Gom cụm SHALL tất định (cùng ảnh + cùng model@version → cùng nhóm, cùng thứ tự) theo `contracts/face-grouping.md`; mỗi ảnh SHALL thuộc nhóm của **mặt chính** (diện tích lớn nhất, ≥ 1,5 × mặt lớn thứ hai), ảnh không có mặt chính SHALL vào mục "Ảnh nhóm/không xác định"; trên bộ đánh giá 300 ảnh BCubed F1 SHALL ≥ 0,90. | FR-137, US-079, DEC-109 |
| REQ-U08-17 | Event | WHEN người dùng đổi tên, gộp, tách (kéo ảnh sang nhóm khác) hoặc ẩn một nhóm, hệ thống SHALL cập nhật ngay, ghi nhận sửa tay để lần gom lại (ảnh mới thêm) không ghi đè sửa tay, và tên nhóm SHALL là văn bản người dùng nhập (mặc định "Người 1…n", không gợi ý danh tính). | FR-137, DEC-109 |
| REQ-U08-18 | Event | WHEN người dùng áp preset hoặc đồng bộ "theo nhóm người" (chọn ảnh chủ cho từng nhóm, hệ số Amount retouch 0–150 % cho từng nhóm), hệ thống SHALL tạo một job `batch.sync` duy nhất áp lần lượt cho từng nhóm theo REQ-U08-03…08; 100 ảnh retouch theo profile mặc định đến khi xuất xong SHALL ≤ 15 phút Tier B. | FR-138, US-080, NFR-012 |
| REQ-U08-19 | Event | WHEN người dùng xuất nhiều ảnh (hộp thoại P12) trong khi đã có job đang chạy, hệ thống SHALL thêm job vào `JobQueue` (trạng thái `queued`) thay vì chạy song song, hiển thị vị trí trong hàng; tối đa 1 job `export.batch` chạy cùng lúc (song song bên trong job do P12 quyết định); job `batch.sync` SHALL được ưu tiên trước job xuất đang chờ. | FR-139, FR-147, DEC-050, DEC-110 |
| REQ-U08-20 | Event | WHEN người dùng tạm dừng một job, hệ thống SHALL ngừng bắt đầu ảnh mới, hủy ảnh đang dở (xóa tệp tạm) và phát `job://paused{jobId, reason:'user'}` ≤ 2 s; WHEN tiếp tục, SHALL làm lại các ảnh dở từ đầu và tiếp các ảnh còn lại theo bản chụp tham số đã lưu. | FR-139, US-081, DEC-049, DEC-110 |
| REQ-U08-21 | Event | WHEN người dùng hủy job (hoặc `Esc` trên dòng job đang chọn rồi xác nhận), hệ thống SHALL dừng ≤ 2 s (mục tiêu ≤ 200 ms theo REQ-F04-11), xóa tệp dở, giữ nguyên tệp đã xuất xong và hiển thị tóm tắt "đã xuất k/N". | FR-139, US-081, REQ-F04-11 |
| REQ-U08-22 | Ubiquitous | `JobQueue` SHALL lưu bền vào `%LOCALAPPDATA%\LiteRAW\queue\queue.json` (ghi nguyên tử, `contracts/queue.schema.json`) gồm cấu hình job và bản chụp tham số mỗi ảnh tại thời điểm xếp hàng (REQ-P12-02); tệp SHALL không chứa embedding/ảnh và chỉ chứa `imageId` + đường dẫn đích do người dùng chọn. | FR-139, NFR-029, DEC-110 |
| REQ-U08-23 | Event | WHEN ứng dụng khởi động và `queue.json` còn job chưa xong (crash/thoát giữa chừng), hệ thống SHALL hiển thị "Còn N tác vụ chưa xong" với Tiếp tục / Xem / Bỏ; job SHALL không tự chạy lại khi chưa có xác nhận; ảnh đã xuất xong SHALL không bị xuất lại. | FR-139, NFR-029, DEC-110 |
| REQ-U08-24 | Ubiquitous | Trong suốt job hàng loạt, giao diện SHALL phản hồi (cuộn lưới ≥ 30 FPS, kéo slider ảnh đang mở theo NFR-004 Tier B với suy giảm ≤ 20 %), RAM tiến trình SHALL ≤ 2,5 GB khi xuất 100 × 24MP và thời gian SHALL ≤ 6 phút Tier B. | FR-147, NFR-006, NFR-016, Hiến chương 3.4 |
| REQ-U08-25 | Ubiquitous | Màn hình hàng đợi SHALL liệt kê job (loại, tiến độ k/N, ETA, lỗi), cho đổi thứ tự job `queued` (kéo hoặc `Alt+↑/↓`), xem lỗi từng ảnh và "Thử lại ảnh lỗi"; cập nhật tiến độ ≤ 10 lần/s; thanh trạng thái U01 SHALL hiển thị số job và tiến độ tổng. | FR-139, US-081, DEC-030 |
| REQ-U08-26 | Ubiquitous | Mọi chuỗi U08 SHALL qua key i18n (vi trước, en cùng PR); mọi control SHALL có tool-leaf 4 trường; số ảnh dùng ICU plural; mọi hộp thoại/danh sách SHALL điều khiển được bằng bàn phím, đọc được bằng NVDA, đạt WCAG 2.2 AA. | Hiến chương 5, 6, 11, NFR-051, NFR-057, DEC-007 |
| REQ-U08-27 | Ubiquitous | Log của U08 SHALL chỉ chứa số lượng, thời gian, `jobId`, mã lỗi — không đường dẫn đầy đủ, tên tệp hay tên nhóm người. | Hiến chương 1.4, NFR-048, REQ-F06-03 |
| REQ-U08-28 | Event | WHEN người dùng chọn "Khớp phơi sáng/WB…" với ảnh tham chiếu (mặc định ảnh chủ, đổi được trong tập chọn) và ≥ 1 ảnh đích, hệ thống SHALL cho tích riêng "Phơi sáng" và "Cân bằng trắng" (mặc định cả hai) rồi chạy job `batch.match`; mọi ảnh SHALL được đo trên ảnh proxy render ≤ 0,5 MP của N07 (sau WB + exposure, trước tone/DRT, tuyến tính scene-referred), kênh bị cắt (≥ 0,98 hoặc ≤ 0,002) bị loại khỏi thống kê. | FR-136, US-078, DEC-150 |
| REQ-U08-29 | Ubiquitous | Độ sáng mục tiêu mỗi ảnh SHALL là **mean L\* cắt 5 % hai đuôi, trọng số tâm** (Gaussian σ = 0,35 × cạnh ngắn, tâm khung; dùng mask chủ thể M03 thay trọng số khi có) tính từ Y tuyến tính; `ΔEV` SHALL được giải bằng chia đôi cố định 24 vòng trên `L*(Y·2^ΔEV) = L*_tham_chiếu` (đơn điệu), ghi `exposure.ev = ev_hiện_tại + ΔEV` (tuyệt đối, kẹp theo biên P05 ±5 EV). Trung tính SHALL ước lượng bằng auto WB của P05 (shades-of-gray p = 6, loại vùng cắt); `wb.temp_k`/`wb.tint` đích (`wb.mode = custom`) SHALL được giải bằng Newton ≤ 8 vòng qua `resolve` P05 sao cho trung tính render của đích khớp tham chiếu. Kết quả SHALL tất định (cùng ảnh + cùng tham chiếu + cùng phiên bản → cùng giá trị bit-identical, không phụ thuộc số luồng/GPU). | FR-136, REQ-P05-02, REQ-P05-03, REQ-P05-08, DEC-150 |
| REQ-U08-30 | Unwanted | IF với một ảnh đích: |ΔEV| > 3, hoặc > 40 % điểm ảnh bị cắt, hoặc không ước lượng được trung tính, hoặc Newton không hội tụ, hoặc `temp_k`/`tint` ngoài biên P05 THEN hệ thống SHALL bỏ qua ảnh đó (không ghi, không đổi params) và ghi `skipped[]` với lý do `clipped`/`extreme`/`no_neutral`; các ảnh khác SHALL vẫn được áp. Tham chiếu bị cắt > 40 % hoặc không có trung tính SHALL làm job lỗi `E_INVALID_ARG` trước khi ghi bất kỳ ảnh nào. | FR-136, REQ-U08-05, Hiến chương 12.1 |
| REQ-U08-31 | Ubiquitous | Kết quả khớp SHALL được áp như đồng bộ nhóm `tone`(chỉ `exposure.ev`)+`wb`(chỉ `mode/temp_k/tint`) bằng một patch `source = 'sync'`, một entry History `common.history.match_exposure_wb` mỗi ảnh gắn cùng `batchId`, hoàn tác lô bằng REQ-U08-06 và báo cáo `SyncReport` chung; các path khác SHALL bit-identical. Sau khi khớp, chênh lệch **mean L\*** giữa ảnh đích và tham chiếu (cùng công thức REQ-U08-29, đo lại trên render sau khi áp) SHALL ≤ 2 cho ảnh đã áp; không dùng/lưu model hay dữ liệu ngoài sidecar. | FR-136, DEC-106, DEC-150, NFR-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U08-01** (REQ-U08-01, -02) — Given ảnh A đã chỉnh tone, HSL, crop, mask bán kính, mịn da, When Chép với mặc định rồi Dán sang ảnh B, Then mọi path nhóm tone/color/look/detail/effects/wb/optics của B = A; crop, mask, retouch của B bit-identical trước khi dán; hộp thoại không có mục `heal`; lần Chép sau nhớ lựa chọn.
  - Kiểm chứng: TC-UNIT-BAT-001, TC-INT-BAT-001
- **AC-U08-02** (REQ-U08-03, -05) — Given 10 ảnh trong đó 1 sidecar chỉ đọc và 1 sidecar `schema_version` mới hơn, When Dán, Then 8 ảnh đổi với đúng 1 entry History `paste_settings` cùng `batchId`, 2 ảnh vào `skipped[]` với lý do; tệp gốc không đổi (hash); với 1 ảnh đang mở, frame preview mới bắt đầu ≤ 100 ms.
  - Kiểm chứng: TC-INT-BAT-002, TC-UNIT-BAT-002
- **AC-U08-03** (REQ-U08-04) — Given 200 RAW 24MP trên SSD Tier B, When Đồng bộ nhóm mặc định, Then mọi sidecar ghi xong < 3 s (p95 của 5 lần), `job://done{kind:'batch.sync'}` có `ok=200`; lưới vẫn cuộn ≥ 30 FPS khi thumbnail làm mới.
  - Kiểm chứng: TC-PERF-BAT-001, TC-E2E-005
- **AC-U08-04** (REQ-U08-06) — Given lô đồng bộ 200 ảnh vừa xong và ảnh #7 đã được chỉnh tiếp, When "Hoàn tác đồng bộ", Then 199 ảnh về tham số trước lô (so canonical bytes), ảnh #7 giữ nguyên và được báo; hoàn tất < 3 s.
  - Kiểm chứng: TC-INT-BAT-003
- **AC-U08-05** (REQ-U08-07) — Given ảnh chủ mịn da 60 (ngữ cảnh "Chân dung"), ảnh đích ngữ cảnh "Kỷ yếu" (mức 1), When đồng bộ nhóm retouch, Then giá trị đích ≤ trần mức 1 của R06 và `SyncReport.limited` liệt kê ảnh bị kẹp; chỉnh tay sau đó trên ảnh đích không bị kẹp.
  - Kiểm chứng: TC-INT-BAT-004
- **AC-U08-06** (REQ-U08-08) — Given ảnh chủ có lớp liquify mặt và 5 ảnh đích (1 ảnh không có mặt), When đồng bộ có tích `liquify`, Then hộp xác nhận hiện "5 ảnh / 4 mặt"; Hủy → không ảnh nào có lớp liquify; Đồng ý → 4 ảnh có lớp gắn `faceId` đích, 1 ảnh trong `skipped[]`.
  - Kiểm chứng: TC-INT-BAT-005, TC-E2E-BAT-001
- **AC-U08-07** (REQ-U08-09, -10) — Given 50 ảnh chọn, Tự đồng bộ bật, When kéo slider Exposure trên ảnh chủ 10 s, Then p95 độ trễ preview ảnh chủ ≤ 33 ms (Tier B) và chênh so với khi tắt ≤ 2 ms; ≤ 3 s sau khi thả, 49 sidecar có exposure mới; crop/mask không đổi; Undo trên ảnh chủ không lan; bỏ chọn còn 1 ảnh → công tắc tự tắt.
  - Kiểm chứng: TC-PERF-BAT-002, TC-INT-BAT-006
- **AC-U08-08** (REQ-U08-11) — Given 20 ảnh chọn, When đổi ảnh chủ bằng `Alt+Click`/phím, Then lựa chọn giữ 20 ảnh, ảnh chủ có viền 2 px + biểu tượng (không chỉ màu), NVDA đọc "ảnh chủ".
  - Kiểm chứng: TC-E2E-BAT-002
- **AC-U08-09** (REQ-U08-12) — Given cờ tắt hoặc model embedding `absent`/bị license gate chặn, When mở Thư viện, Then không có mục "Nhóm theo người" trong menu/panel, chép/dán/đồng bộ/hàng đợi chạy đầy đủ; Given cờ bật + model `ready`, Then mục hiện.
  - Kiểm chứng: TC-UNIT-BAT-003, TC-E2E-BAT-003
- **AC-U08-10** (REQ-U08-13, -14) — Given thư mục chưa đồng ý, When "Nhóm theo người" rồi Từ chối, Then `faces.db` không có bản ghi nào cho thư mục; When Đồng ý, Then embedding chỉ có trong `faces.db` (mở bằng SQLite thường không đọc được giá trị — đã mã hóa), quét sidecar/tệp xuất/log/gói chẩn đoán không thấy vector hay ảnh cắt; proxy ghi 0 kết nối mạng.
  - Kiểm chứng: TC-INT-BAT-007, TC-E2E-BAT-004, TC-E2E-016
- **AC-U08-11** (REQ-U08-15) — Given 300 ảnh đã gom, When "Xóa dữ liệu khuôn mặt của thư mục", Then ≤ 2 s, `faces.db` không còn bản ghi của thư mục, sidecar không chứa nhãn nhóm, thiết lập đã áp giữ nguyên.
  - Kiểm chứng: TC-INT-BAT-008
- **AC-U08-12** (REQ-U08-16) — Given bộ FACE-GROUP-300 (300 ảnh, ≥ 12 người, có nhãn, đa dạng tông da Monk), When gom 2 lần trên CPU và GPU, Then kết quả giống hệt nhau giữa các lần, BCubed F1 ≥ 0,90, và chênh F1 giữa nhóm Monk 1–4/5–7/8–10 ≤ 0,05; ảnh 2 mặt bằng nhau vào "Ảnh nhóm".
  - Kiểm chứng: TC-INT-BAT-009, TC-PERF-BAT-003
- **AC-U08-13** (REQ-U08-17) — Given nhóm "Người 3", When đổi tên "Cô dâu", gộp với "Người 5", kéo 2 ảnh sang "Người 1", rồi thêm 20 ảnh mới và gom lại, Then tên/gộp/di chuyển tay được giữ; 20 ảnh mới được xếp; tên mặc định không chứa gợi ý danh tính.
  - Kiểm chứng: TC-UNIT-BAT-004
- **AC-U08-14** (REQ-U08-18) — Given 100 ảnh chân dung thuộc 4 nhóm người, When áp "Retouch theo nhóm" với hệ số 80/100/100/120 % rồi xuất JPEG 2048 px, Then một job `batch.sync` + một job `export.batch`, tổng ≤ 15 phút Tier B; giá trị retouch mỗi ảnh = recipe × hệ số rồi qua `limit()`.
  - Kiểm chứng: TC-PERF-BAT-004, TC-INT-BAT-010
- **AC-U08-15** (REQ-U08-19, -25) — Given job xuất 200 ảnh đang chạy, When người dùng xuất thêm 2 lô và chạy một Đồng bộ, Then 2 lô ở `queued` với vị trí 1, 2; job đồng bộ chạy trước chúng; kéo lô 2 lên đầu → thứ tự đổi; tiến độ ≤ 10 sự kiện/s; thanh trạng thái hiển thị "3 tác vụ".
  - Kiểm chứng: TC-UNIT-BAT-005, TC-E2E-BAT-005
- **AC-U08-16** (REQ-U08-20, -21) — Given job xuất 200 ảnh ở ảnh 57, When Tạm dừng, Then ≤ 2 s có `job://paused{reason:'user'}`, không còn `.tmp` ở đích; Tiếp tục → ảnh dở xuất lại, tổng 200 tệp, không trùng; When Hủy ở ảnh 120, Then ≤ 2 s (p95 ≤ 200 ms) `job://cancelled`, tóm tắt "đã xuất 119/200".
  - Kiểm chứng: TC-INT-BAT-011, TC-E2E-005
- **AC-U08-17** (REQ-U08-22, -23) — Given job xuất đang chạy, When kill tiến trình rồi mở lại, Then hộp "Còn 1 tác vụ chưa xong", job không tự chạy; Tiếp tục → chỉ ảnh chưa xong được xuất, theo bản chụp tham số lúc xếp hàng dù sidecar đã bị sửa sau đó; `queue.json` hợp lệ schema và không chứa tên tệp nguồn.
  - Kiểm chứng: TC-INT-BAT-012, TC-E2E-BAT-006
- **AC-U08-18** (REQ-U08-24) — Given xuất 100 × 24MP JPEG q90 2048 px trên Tier B, When chạy, Then ≤ 6 phút, peak working set ≤ 2,5 GB, cuộn lưới ≥ 30 FPS và p95 slider ảnh đang mở ≤ 40 ms trong suốt job.
  - Kiểm chứng: TC-PERF-BAT-005, TC-E2E-005
- **AC-U08-19** (REQ-U08-26) — Given NVDA và chỉ bàn phím, When chép → chọn nhóm → dán → mở hàng đợi → tạm dừng → hủy, Then mọi bước làm được, focus không lạc, trạng thái đọc qua `aria-live`; axe 0 vi phạm nghiêm trọng (vi và en); `i18n:check` sạch cho `ui/src/lib/batch/**`.
  - Kiểm chứng: TC-E2E-BAT-007, TC-E2E-021, TC-UNIT-BAT-006
- **AC-U08-20** (REQ-U08-27) — Given chạy toàn bộ bộ E2E U08 với đường dẫn Unicode, When grep log + gói chẩn đoán, Then 0 khớp tên tệp/thư mục người dùng và 0 khớp tên nhóm người nhập tay.
  - Kiểm chứng: TC-INT-BAT-013, TC-E2E-018
- **AC-U08-21** (REQ-U08-28, -29, -31) — Given BATCH-MATCH-20 (20 RAW cùng buổi, phơi sáng lệch −2…+2 EV, WB lệch 3500–7500 K) và ảnh #1 làm tham chiếu, When "Khớp phơi sáng/WB" cả hai tích, Then với mọi ảnh đã áp |mean L\*(đích) − mean L\*(tham chiếu)| ≤ 2 và trung tính render lệch ≤ ΔE00 2 (ΔE00 theo MT-1); mỗi ảnh đúng 1 entry History `match_exposure_wb` cùng `batchId`; path khác bit-identical; chạy 2 lần (CPU, GPU, 1 và 8 luồng) → giá trị `exposure.ev/temp_k/tint` giống hệt bit.
  - Kiểm chứng: TC-UNIT-BAT-007, TC-INT-BAT-014
- **AC-U08-22** (REQ-U08-30, -31) — Given tập có 1 ảnh cháy sáng > 40 %, 1 ảnh tối cần +4 EV, 1 ảnh đơn sắc không trung tính và 17 ảnh bình thường, When khớp, Then 3 ảnh vào `skipped[]` với lý do `clipped`/`extreme`/`no_neutral`, sidecar 3 ảnh đó không đổi (hash), 17 ảnh áp đạt AC-U08-21; When "Hoàn tác đồng bộ", Then 17 ảnh về tham số trước lô < 3 s; Given tham chiếu cháy sáng > 40 %, Then job lỗi `E_INVALID_ARG` và không ảnh nào đổi. Với 200 ảnh, khớp xong ≤ 20 s (Tier B, SSD, đã có proxy trong cache).
  - Kiểm chứng: TC-INT-BAT-015, TC-PERF-BAT-006

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Dán vào 1 ảnh đang mở | preview bắt đầu ≤ 100 ms | E2E timing | TC-INT-BAT-002 |
| Đồng bộ 200 ảnh (sidecar) | < 3 s p95, Tier B SSD | bench | TC-PERF-BAT-001 |
| Hoàn tác lô 200 ảnh | < 3 s | bench | TC-INT-BAT-003 |
| Tự đồng bộ — ảnh chủ | p95 ≤ 33 ms Tier B, tăng ≤ 2 ms | timestamp input→present | TC-PERF-BAT-002 |
| Tự đồng bộ — 49 ảnh còn lại | ≤ 3 s sau thao tác cuối | integration | TC-INT-BAT-006 |
| Nhóm theo người 300 ảnh 24MP | ≤ 3 phút Tier B (gồm phát hiện mặt); ≤ 60 s khi `FaceSet` đã cache; CPU ≤ 12 phút | bench | TC-PERF-BAT-003 |
| Độ đúng gom nhóm | BCubed F1 ≥ 0,90; chênh theo Monk ≤ 0,05 | harness eval | TC-INT-BAT-009 |
| Xóa dữ liệu khuôn mặt | ≤ 2 s | integration | TC-INT-BAT-008 |
| Retouch theo nhóm 100 ảnh → xuất | ≤ 15 phút Tier B (NFR-012) | bench | TC-PERF-BAT-004 |
| Xuất 100 × 24MP JPEG 2048 px | ≤ 6 phút Tier B; RAM ≤ 2,5 GB | bench | TC-PERF-BAT-005 |
| Tạm dừng / hủy | ≤ 2 s (hủy p95 ≤ 200 ms) | integration | TC-INT-BAT-011 |
| Khớp phơi sáng/WB — độ chính xác | mean L\* chênh ≤ 2 (FR-136) | harness trên BATCH-MATCH-20 | TC-INT-BAT-014 |
| Khớp phơi sáng/WB 200 ảnh | ≤ 20 s Tier B SSD (đề xuất, Q-U08-10) | bench | TC-PERF-BAT-006 |
| UI trong job | cuộn ≥ 30 FPS; slider ≤ 40 ms p95 | E2E | TC-E2E-005 |
| Độ chính xác màu | Không áp dụng — U08 không đổi toán ảnh; preview ≈ export do P11/P12 | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Vị trí:** Thư viện (lưới, chuột phải, thanh công cụ chọn nhiều), Chỉnh sửa (filmstrip, nút Đồng bộ + công tắc Tự đồng bộ ở cuối panel phải), panel trái Thư viện "Người" (khi REQ-U08-12 thỏa), module Xuất → tab "Hàng đợi" (SCR-07), thanh trạng thái U01 (`view.status.jobs`).
- **Tool-leaf mới (4 trường):** `batch.copy.button`, `batch.paste.button`, `batch.sync.button`, `batch.sync.auto_toggle`, `batch.sync.primary`, `batch.groups.{tone,color,look,detail,effects,wb,optics,crop_aspect,crop,masks,retouch,liquify}` (dùng lại nhãn `preset.group.*` của L01 khi trùng), `batch.groups.select_all`, `batch.undo_batch`, `batch.faces.run`, `batch.faces.rename`, `batch.faces.merge`, `batch.faces.split`, `batch.faces.hide`, `batch.faces.delete_data`, `batch.faces.amount_scale`, `batch.queue.pause`, `batch.queue.resume`, `batch.queue.cancel`, `batch.queue.reorder`, `batch.queue.retry_failed`.
- **Chuỗi thường mới:** `batch.copy.dialog_title`, `batch.sync.dialog_title`, `batch.sync.n_targets` (ICU plural), `batch.sync.auto_on` (`{n}`), `batch.report.{ok,skipped,failed,limited}` (ICU), `batch.report.reason.{readonly,newer_schema,locked,no_face}`, `batch.liquify_confirm.{title,body}` (`{images}`, `{faces}`), `batch.faces.{consent_title,consent_body,consent_accept,consent_decline,group_default_name,group_multi,empty,model_needed}`, `batch.queue.{title,empty,position,eta,paused,resume_prompt_title,resume_prompt_body}`, `common.history.paste_settings` (đã đề xuất ở P13), `common.history.sync_batch`.
- **Hướng dẫn:** `10-xu-ly-hang-loat-va-xuat-anh#hang-loat` (cập nhật bước 3 theo nhóm mặc định; bước 4 "Cân bằng phơi sáng loạt" theo REQ-U08-28…31); anchor mới đề xuất `#nhom-theo-nguoi`, `#hang-doi`; mục quyền riêng tư khuôn mặt trong `12-cau-hoi-thuong-gap`.
- **Văn phong:** hộp đồng ý dữ liệu khuôn mặt dùng ngôn ngữ thường, không dọa, nêu "chỉ trên máy này", "xóa bất cứ lúc nào"; không dùng từ "nhận dạng danh tính".
- **A11y:** REQ-U08-26; danh sách nhóm người là `listbox` có tên; kéo-thả luôn có thay thế bằng phím (menu "Chuyển sang nhóm…", `Alt+↑/↓` cho hàng đợi).

## 7. Dữ liệu & hợp đồng
- `contracts/copy-groups.md` — nhóm chép/dán/đồng bộ, ánh xạ path, mặc định, quy tắc đặc biệt (mask, retouch, liquify).
- `contracts/batch_types.rs` — `MatchRequest`, `CopyGroup`, `SettingsClipboard`, `SyncRequest`, `SyncReport`, `AutoSyncState`, `FaceGroup`, `FaceGroupingResult`, `QueuedJob`, `JobQueueState` (nguồn sự thật Rust, DEC-012).
- `contracts/ipc-batch.md` — command & event: `batch_copy`, `batch_paste`, `batch_sync`, `batch_undo`, `batch_match`, `batch_auto_sync_set`, `face_group_run`, `face_group_list`, `face_group_edit`, `face_data_delete`, `face_consent_get/set`, `exp_queue_list`, `exp_pause`, `exp_resume`, `exp_queue_reorder`, `exp_queue_retry_failed`, `exp_queue_discard`.
- `contracts/queue.schema.json` — tệp `queue.json` bền.
- `contracts/face-grouping.md` — pipeline embedding, gom cụm, chỉ số, kho `faces.db`, chính sách riêng tư.
- Sidecar (P13): chỉ thêm `meta.last_batch_id` (đề xuất, phục vụ hoàn tác lô) — **không** có embedding/nhãn nhóm người; History entry dùng `label_key` `common.history.paste_settings`.
- Cài đặt (U09 sở hữu tệp): `batch.copy_groups_last` (mảng nhóm), `batch.face_group_enabled` (cờ người dùng), `batch.queue_max_concurrent_exports = 1` (cố định 1.0).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** P13 (ghi sidecar hàng loạt, History, `apply_ops`), P02 (ParamStore, `source`), L01 (bảng lớp/nhóm `amount-rules.md`, `preset_apply`), R06 (`limit`), R05 (cờ `requires_confirmation`), M03 (`FaceSet`, ghép `faceId`), M02 (license gate, `ai_model_ensure`, VRAM, `AiResultCache`), P12 (`exp_start/cancel`, `job://paused|prompt`), P11 (thumbnail ưu tiên thấp), U02 (chọn nhiều, thumbnail "đã chỉnh", gỡ thư mục), U01 (ShortcutRegistry, thanh trạng thái, toast/dialog), F04 (JobRegistry).
- **Rủi ro:** không có model embedding khuôn mặt có license thương mại rõ ràng (RISK-004; các model phổ biến huấn luyện trên tập dữ liệu chỉ cho phi thương mại) → tính năng sau cờ, phát hành 1.0 không cần nó (REQ-U08-12; Q-15).
- **Rủi ro:** embedding khuôn mặt là dữ liệu sinh trắc — dữ liệu cá nhân nhạy cảm theo Luật 91/2025/QH15 (RISK-013, BLK-011): cần căn cứ pháp lý/đồng ý của **người trong ảnh**, không chỉ của nhiếp ảnh gia (Q-14).
- **Rủi ro:** tự đồng bộ cạnh tranh GPU/IO với preview → job ưu tiên thấp, chỉ ghi sidecar, thumbnail làm mới sau idle; đo bằng TC-PERF-BAT-002.
- **Rủi ro:** đồng bộ retouch sang ảnh khác người gây "đổi mặt" ngoài ý muốn → retouch/liquify mặc định không chọn, liquify cần xác nhận, R06 kẹp (Hiến chương 7.1, 7.4; RISK-007).
- **Rủi ro:** bias gom nhóm theo tông da → chỉ số chênh theo Monk trong AC-U08-12.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-U08-01 — Nhóm chép mặc định và danh sách nhóm (DEC-105 đề xuất): WB **có** tích mặc định khi đồng bộ (khác preset — guide 10 bước 3 đồng bộ WB), crop/mask/retouch/liquify không tích. UX Lead + Trend Curator xác nhận. — UX Lead — S7
- [ ] Q-U08-02 — Hoàn tác lô (DEC-106): ảnh đã chỉnh tiếp sau lô giữ nguyên (không ghi đè) — PM xác nhận hành vi; cần trường `meta.last_batch_id` trong sidecar → gộp vào CHG P13 kế tiếp. — PM + Tech Lead — S7
- [ ] Q-U08-03 — Tự đồng bộ lan giá trị tuyệt đối hay chênh lệch tương đối (Lightroom dùng tuyệt đối cho slider vừa đổi). Spec chọn tuyệt đối (DEC-107). — UX Lead — S7
- [ ] Q-U08-04 — Model embedding khuôn mặt cho 1.0 (DEC-108; Q-15 cấp PO): chưa có ứng viên qua license gate (code + weights + dataset thương mại). Nếu không có trước S8, FR-137/FR-138-theo-nhóm chuyển v1.x, cờ tắt khi phát hành. — AI/Retouch Engineer + Legal — S7
- [ ] Q-U08-05 — Căn cứ pháp lý xử lý dữ liệu sinh trắc của người trong ảnh (Q-14 cấp PO): đồng ý trong app (của người dùng) có đủ không, cần điều khoản trong chính sách riêng tư và hướng dẫn nhiếp ảnh gia xin đồng ý khách hàng? — Legal + PM — S7
- [ ] Q-U08-06 — Chỉ số "gom đúng ≥ 90 %" (FR-137, US-079) chưa định nghĩa; spec chọn BCubed F1 (DEC-109) trên bộ FACE-GROUP-300 cần thu thập có release và đa dạng Monk (chung quy trình bộ eval M03). — QA + AI/Retouch Engineer — S7
- [ ] Q-U08-07 — Command mới (`batch_copy/paste/sync/undo`, `batch_auto_sync_set`, `face_*`, `exp_queue_reorder/retry_failed/discard`) thay `batch_apply_params`/`batch_auto_group` của 05_API_CONTRACTS §10; event `job://queue-changed` mới. Tech Lead duyệt, cập nhật 05_API_CONTRACTS. — Tech Lead — S7
- [ ] Q-U08-08 — Hàng đợi chỉ 1 job xuất đồng thời (DEC-110) có đủ cho máy Tier A (CPU nhiều lõi) không, hay cho phép 2 khi RAM ≥ 32 GB? Mặc định 1 để giữ FR-147 RAM ≤ 2,5 GB. — Tech Lead — S8
- [ ] Q-U08-09 — Phím `Ctrl+Alt+Shift+S` cho Tự đồng bộ chưa có trong 01_UX §6 — UX duyệt cùng Q-U01-02. — UX Lead — S7
- [ ] Q-U08-10 — Khớp phơi sáng/WB (DEC-150): xác nhận công thức (mean L\* cắt đuôi + trọng số tâm, ngưỡng |ΔEV| ≤ 3, cắt ≤ 40 %, ngân sách 200 ảnh ≤ 20 s) trên BATCH-MATCH-20; không có chủ thể/mask thì dùng trọng số tâm. — AI/Retouch Engineer + QA — S8
