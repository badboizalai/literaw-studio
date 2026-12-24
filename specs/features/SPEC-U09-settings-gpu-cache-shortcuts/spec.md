---
id: SPEC-U09
title: Cài đặt — màn hình Cài đặt có tìm kiếm, schema settings v2, chọn GPU/backend, chất lượng preview, quản lý cache & đường dẫn, tùy chỉnh phím tắt
status: Approved
version: 0.2
owner: Frontend/UX Engineer (A, R) · Tech Lead (R — chọn GPU, di chuyển dữ liệu) · UX Lead (C — bố cục, phím tắt) · QA (C)
refs:
  fr: [FR-176, FR-177, FR-178, FR-179, FR-180, FR-181, FR-171]
  us: [US-100, US-101, US-102, US-106, US-097]
  nfr: [NFR-004, NFR-014, NFR-015, NFR-018, NFR-020, NFR-023, NFR-025, NFR-026, NFR-027, NFR-029, NFR-033, NFR-051, NFR-053, NFR-057, NFR-058]
  adr: [ADR-002, ADR-005, ADR-006, ADR-008]
---
# SPEC-U09 — Cài đặt, chọn GPU, quản lý cache, phím tắt

> Nguồn: `docs/03-requirements/01_SRS_FUNCTIONAL.md` (Settings & Performance FR-176…182, FR-171), `docs/02-ba/03_USER_STORIES.md` (US-097, US-100…102, US-106), `docs/05-ux/01_UX_PRINCIPLES_IA.md` (SCR-09, SCR-11, §6 phím tắt), `docs/04-architecture/06_DATA_MODEL_FORMATS.md` §7 (Settings), `docs/07-engineering/05_API_CONTRACTS.md` §3, `docs/08-qa/05_E2E_UAT_PLAN.md` (TC-E2E-019). Hiến chương Điều 1, 2, 3, 5, 6, 11, 12.1. Nền tảng: SPEC-U01 (shell, `ShortcutRegistry`, theme/cỡ chữ, dialog host), SPEC-F05 (`setLocale`, cài đặt tooltip), SPEC-P11 (`MemoryBudget`, chất lượng preview, luồng), SPEC-M02 (provider AI, cache AI, model), SPEC-U02 (cache thumbnail), SPEC-U07 (`app_gpu_selftest`, kết quả GPU onboarding), SPEC-F06 (mức log, thư mục log, safe mode). Quyết định áp dụng: DEC-007, DEC-010, DEC-011, DEC-012, DEC-019, DEC-041, DEC-042, DEC-101, DEC-102, DEC-111…DEC-114, DEC-162; duyệt ở CHG-0053.

## 1. Bối cảnh & mục tiêu
Người dùng có laptop 2 GPU (P5) muốn dùng GPU rời; người mới (P6) muốn giao diện sáng và không để cache chiếm ổ C; người chuyên (P4) muốn phím tắt giống Lightroom. Cài đặt hiện rải rác: mỗi spec (F05, P11, M02, U01, U02, F06) khai trường riêng trong `settings.json` với giá trị mâu thuẫn (`tooltip.delay_ms` 450 vs 400, `work_space: prophoto` vs Rec.2020, `cache_max_gb` vs `ai_max_mb`). U09 (1) **sở hữu tệp `settings.json`**: schema v2 thống nhất, migration, validate, ghi nguyên tử; (2) cung cấp **màn hình Cài đặt** (SCR-09) có tìm kiếm, áp ngay không cần "Lưu"; (3) **chọn GPU/backend** đổi nóng ≤ 5 s, có rollback an toàn; (4) **quản lý cache & đường dẫn** (dung lượng, giới hạn, xóa, di chuyển có xác nhận); (5) **tùy chỉnh phím tắt** có phát hiện xung đột và bộ phím `lightroom` (nhãn UI trung tính, §9 Q-U09-04).

## 2. Phạm vi
- Trong phạm vi:
  - `settings.json` schema v2 (`contracts/settings.schema.json`, Rust `settings_types.rs` là nguồn sự thật): migration v1 → v2, validate từng trường (trường lỗi → default + log, không bỏ cả tệp), ghi nguyên tử, sự kiện `settings://changed{paths[]}`.
  - Màn hình Cài đặt: mở bằng `Ctrl+,` và menu; điều hướng trái theo mục; ô tìm kiếm không dấu; "Đặt lại mục này"; **registry mục** để spec khác (M02 AI, D03 Cập nhật, D04 Bản quyền, D06 Quyền riêng tư, F06 Chẩn đoán) gắn nội dung mà không sửa mã U09.
  - Mục do U09 sở hữu: **Chung** (ngôn ngữ, giao diện tối/sáng/tự động, cỡ chữ 100–150 %, độ sáng nền vùng ảnh), **Gợi ý & hướng dẫn** (tooltip Bật/Chỉ Shift/Tắt, độ trễ theo F05; nút "Bật lại gợi ý" do U07 thêm), **Hiệu năng & GPU** (danh sách adapter, backend DX12/Vulkan/WARP, tier, kiểm tra lại GPU, chất lượng preview Low/Med/High/Tự động, số luồng, số ảnh mở đồng thời), **Bộ nhớ đệm & lưu trữ** (dung lượng từng loại cache, giới hạn, xóa; đổi vị trí cache/model/preset, xem vị trí log; kiểu sidecar), **Phím tắt** (sửa, xung đột, bộ có sẵn, đặt lại, nhập/xuất).
  - IPC mới: `gpu_list_adapters`, `gpu_select`, `cache_stats`, `paths_move`, `settings_reset`; mở rộng `app_clear_cache`.
- **Ngoài phạm vi (Out of scope):**
  - Nội dung mục AI/model (M02), Cập nhật (D03), Bản quyền/kích hoạt (D04), Quyền riêng tư/telemetry (D06), Chẩn đoán/log (F06), Xuất mặc định (P12 preset xuất) — U09 chỉ cung cấp khung + registry.
  - Hiệu chuẩn màn hình/chọn ICC màn hình (FR-182, C, v1); chọn working space (cố định linear Rec.2020 — DEC-019).
  - Đồng bộ cài đặt qua mạng/tài khoản; hồ sơ cài đặt nhiều người dùng.
  - Bảng tra phím tắt (`?`/`Ctrl+/`, FR-171) và cơ chế dispatcher (U01) — U09 chỉ cung cấp lớp ghi đè và trình sửa.
  - Ghi `.xmp` Adobe làm kiểu sidecar (v1.x); thư mục sidecar dự phòng là tùy chọn của P13 (T-P13-13).
  - **Hoãn sau 1.0 (CHG-0053):** đổi thư mục log (khóa ở 1.0, Q-F06-08); thanh trượt độ sáng nền; di chuyển `luts/` và `export-presets/`; phím "xuất như lần trước" (chưa có hành động).
  - Tour/onboarding (U07); trạng thái rỗng các module.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U09-01 | Ubiquitous | `settings.json` (`%APPDATA%\LiteRAW\settings.json`) SHALL theo `contracts/settings.schema.json` v2 sinh từ kiểu Rust; mỗi trường SHALL có default, khoảng hợp lệ và chủ sở hữu (spec) được ghi trong schema; mọi ghi SHALL nguyên tử (tạm + fsync + rename). | 06_DATA_MODEL §7, DEC-012, NFR-029, DEC-111 |
| REQ-U09-02 | Event | WHEN ứng dụng đọc `settings.json` có `schema_version = 1`, hệ thống SHALL migrate sang v2 (bỏ `color.work_space`, `tooltip.enabled` → `tooltip.mode`, `paths.cache_max_gb` → `cache.thumbs_max_gb`, `performance.gpu_adapter` → `gpu.adapter`, `performance.ai_provider` → `ai.provider`, `delay_ms` 450 → 400 chỉ khi bằng đúng 450), giữ bản `settings.v1.bak`, và ghi v2 một lần. | DEC-010, DEC-019, DEC-042, DEC-111 |
| REQ-U09-03 | Unwanted | IF tệp cài đặt hỏng (JSON sai) hoặc một trường sai kiểu/ngoài khoảng THEN hệ thống SHALL dùng default cho **riêng trường đó** (tệp hỏng: đổi tên `.corrupt-<ts>` rồi dùng default toàn bộ), ghi log `warn` gồm path trường (không giá trị chứa đường dẫn), và SHALL không crash; IF `schema_version` lớn hơn bản đang chạy THEN SHALL dùng default trong bộ nhớ và SHALL không ghi đè tệp. | 06_DATA_MODEL §7, Hiến chương 12.1 |
| REQ-U09-04 | Event | WHEN người dùng mở Cài đặt (`Ctrl+,` — hành động `settings.open` của U01, menu Tệp › Cài đặt, nút bánh răng), hệ thống SHALL hiển thị màn hình Cài đặt ≤ 300 ms với mục gần nhất, điều hướng trái và ô tìm kiếm; `Esc` SHALL đóng và trả focus về vị trí trước. | FR-180, SCR-09, NFR-051 |
| REQ-U09-05 | Ubiquitous | Mọi thay đổi trong Cài đặt SHALL áp ngay (không nút "Lưu") qua `settings_set` và phản ánh trong UI ≤ 200 ms, trừ thao tác cần xác nhận (đổi GPU, di chuyển dữ liệu, xóa cache, đặt lại); mỗi mục SHALL có "Đặt lại mục này" có xác nhận. | FR-180, NFR-014, DEC-111 |
| REQ-U09-06 | Event | WHEN người dùng gõ vào ô tìm kiếm Cài đặt, hệ thống SHALL lọc mọi cài đặt theo nhãn, mô tả và từ khóa (vi/en, không dấu, `fold()` của DEC-102) ≤ 100 ms, làm nổi bật kết quả và nhảy tới mục khi chọn. | Hiến chương 6, DEC-102 |
| REQ-U09-07 | Ubiquitous | Màn hình Cài đặt SHALL có registry mục (`SettingsSection{id, order, titleKey, component, minLevel?, keywords[]}`) để spec khác thêm mục; mục chưa có hiện thực SHALL không hiển thị (không có trang trống). | SCR-09, DEC-111 |
| REQ-U09-08 | Ubiquitous | Mục Chung SHALL cho đổi ngôn ngữ (F05 `setLocale`, ≤ 200 ms), giao diện `dark`/`light`/`auto` (mặc định `dark`), cỡ chữ 100/125/150 %, độ sáng nền vùng ảnh (tối/xám 18 %/sáng) — áp không reload; ở 150 % mọi trang Cài đặt SHALL không vỡ bố cục ở 1366×768. | FR-180, US-101, REQ-U01-16, NFR-053, NFR-026 |
| REQ-U09-09 | Event | WHEN mục Hiệu năng & GPU hiển thị, hệ thống SHALL liệt kê mọi adapter từ `gpu_list_adapters` (tên, hãng, VRAM, rời/tích hợp, backend hỗ trợ, tier A/B/C, driver, lý do bị chặn nếu có), đánh dấu adapter đang dùng, chỉ cho chọn Vulkan ở chế độ `advanced` với nhãn "thử nghiệm"; khi U07 đã có `app_gpu_selftest`, SHALL hiển thị kết quả kiểm tra GPU gần nhất và nút "Kiểm tra lại". | FR-176, US-100, NFR-025, REQ-U07-11 |
| REQ-U09-10 | Event | WHEN người dùng chọn adapter/backend khác và xác nhận, hệ thống SHALL lưu phiên làm việc, giải phóng tài nguyên GPU, khởi tạo lại thiết bị và pipeline trên adapter mới, render lại ảnh đang mở mà **không khởi động lại ứng dụng**, toàn bộ ≤ 5 s (Tier B), và không mất chỉnh sửa. | FR-176, US-100, NFR-033, DEC-112 |
| REQ-U09-11 | Unwanted | IF khởi tạo adapter mới thất bại (driver lỗi, thiếu DX12 FL 11_0, mất thiết bị) THEN hệ thống SHALL quay về adapter trước ≤ 5 s, hiển thị lỗi rõ (`common.error.gpu_*` kèm gợi ý cập nhật driver và liên kết guide) và SHALL không lưu lựa chọn lỗi. | FR-176 (AC "phát hiện sai driver báo lỗi rõ"), NFR-023, DEC-112 |
| REQ-U09-12 | Unwanted | IF sau một lần đổi GPU/backend, 2 lần khởi động liên tiếp đều kết thúc bất thường trước khi chạy đủ 60 s THEN lần khởi động thứ 3 SHALL đặt `gpu.adapter = auto`, backend DX12 và hiển thị banner giải thích (bộ đếm `gpu.pending_switch.failed_starts`, `contracts/ipc-settings.md` §3); DX12 cũng lỗi thì theo safe mode F06 (REQ-F06-11). | Hiến chương 12.1, DEC-112 |
| REQ-U09-13 | Ubiquitous | Lựa chọn provider AI (Tự động/GPU/CPU) SHALL mặc định **theo adapter của pipeline** (`ai.adapter = follow_pipeline`); người dùng nâng cao SHALL chọn được adapter AI riêng (id ổn định, không phải LUID) trong mục AI của M02; đổi adapter pipeline SHALL kéo theo AI khi ở `follow_pipeline`. | FR-176, REQ-M02-20, DEC-112 |
| REQ-U09-14 | Event | WHEN người dùng đổi Chất lượng preview (Tự động/Thấp/Vừa/Cao), số luồng CPU (0 = tự động, 1–64) hoặc số ảnh mở đồng thời (1–3), hệ thống SHALL áp ngay không khởi động lại (P11 tính lại `MemoryBudget`) và hiển thị gợi ý ảnh hưởng (RAM/VRAM ước tính). | FR-178, US-106, REQ-P11-10, REQ-P11-13 |
| REQ-U09-15 | Event | WHEN mục Bộ nhớ đệm hiển thị, hệ thống SHALL gọi `cache_stats` và hiển thị theo loại (thumbnail, kết quả AI, tệp tạm) dung lượng đang dùng, giới hạn, số mục, vị trí; số liệu SHALL có ≤ 500 ms (giá trị ước tính hiển thị trước, cập nhật khi quét xong) và định dạng theo locale. | FR-177, US-101 |
| REQ-U09-16 | Ubiquitous | Giới hạn cache thumbnail SHALL đặt được 1–50 GB (mặc định 2 GB), cache AI 0,5–20 GB (mặc định 2 GB); khi vượt giới hạn, chủ sở hữu cache (U02, M02) SHALL dọn LRU ở nền về ≤ 90 %; model AI và dữ liệu khuôn mặt (U08) SHALL không tính là cache và không bị dọn tự động. | FR-177, NFR-020, DEC-042, REQ-U02-09, REQ-M02-20, DEC-114 |
| REQ-U09-17 | Event | WHEN người dùng chọn "Xóa" một loại cache (hoặc "Xóa tất cả cache") và xác nhận, hệ thống SHALL gọi `app_clear_cache{kind}` như job nền, hiển thị dung lượng giải phóng, SHALL không chạm sidecar, preset, model, cài đặt hay ảnh gốc, và UI SHALL không treo. | FR-177, FR-012 (AC "xóa cache không mất dữ liệu chỉnh sửa"), Hiến chương 2, 3.4 |
| REQ-U09-18 | Event | WHEN người dùng đổi vị trí thư mục cache/model/preset và xác nhận, hệ thống SHALL kiểm dung lượng trống (≥ dữ liệu × 1,1) và quyền ghi, sao chép dữ liệu sang vị trí mới (job có tiến độ, hủy được), xác minh, chuyển cấu hình, rồi mới xóa dữ liệu cũ; thất bại/hủy SHALL giữ nguyên vị trí cũ và không mất dữ liệu. Thư mục log SHALL chỉ hiển thị (khóa ở 1.0). | FR-181, US-101, NFR-027, NFR-029, DEC-114, Q-F06-08 |
| REQ-U09-19 | Ubiquitous | Mục "Kiểu sidecar" ở 1.0 SHALL hiển thị `.literaw.json` cạnh ảnh (chỉ đọc, giải thích) và tùy chọn "Tự lưu vào thư mục dự phòng khi thư mục ảnh chỉ đọc" (tắt = hỏi mỗi lần, REQ-P13-14) khi P13 hỗ trợ; đường dẫn hiển thị trong UI SHALL đầy đủ nhưng log SHALL che theo F06. | FR-181, REQ-F06-03, Hiến chương 1.4 |
| REQ-U09-20 | Ubiquitous | Mục Phím tắt SHALL liệt kê mọi hành động của `ShortcutRegistry` (nhóm theo phạm vi, tìm không dấu), cho gán/xóa/thêm tổ hợp, đặt lại từng hành động hoặc tất cả, và chọn bộ `literaw` (mặc định) hoặc `lightroom` (`contracts/shortcuts.lightroom.json`); thay đổi SHALL lưu dạng ghi đè `shortcuts.overrides` và có hiệu lực ngay (kể cả bảng tra, menu và tooltip). Hành động mới trùng phím với ghi đè của người dùng SHALL không nhận phím đó và SHALL có ghi chú trong danh sách. | FR-179, US-102, FR-171, DEC-113 |
| REQ-U09-21 | Event | WHEN người dùng gán một tổ hợp đã dùng bởi hành động khác cùng phạm vi (hoặc global↔module), hệ thống SHALL báo xung đột nêu tên hành động kia và cho "Thay thế" (gỡ khỏi hành động kia) hoặc "Hủy"; trạng thái lưu SHALL luôn có 0 xung đột theo kiểm tra của U01. | FR-179 (AC "xung đột phím được phát hiện"), REQ-U01-10, DEC-113 |
| REQ-U09-22 | Unwanted | IF người dùng gán tổ hợp dành riêng (`Esc`, `F1`, `F6`, `Shift+F6`, `Alt+F4`, `Ctrl+Alt+Delete`, phím có `Win`, `Ctrl+,`) hoặc phím chỉ là phím bổ trợ THEN hệ thống SHALL từ chối với thông báo; khi ghi phím, SHALL bỏ qua sự kiện trong lúc IME đang soạn (Telex/VNI). | REQ-U01-11, NFR-051, DEC-113 |
| REQ-U09-23 | Event | WHEN người dùng chọn Xuất/Nhập phím tắt, hệ thống SHALL ghi/đọc tệp `.literaw-shortcuts.json` (chỉ `overrides` + `preset`), validate schema, bỏ hành động không tồn tại và báo, từ chối tệp tạo xung đột chưa giải quyết. | FR-179 |
| REQ-U09-24 | Ubiquitous | Mọi control trong Cài đặt SHALL có tool-leaf 4 trường và nhãn đọc màn hình; trang Cài đặt điều khiển được hoàn toàn bằng bàn phím (`Tab`, mũi tên trong điều hướng mục, `Enter` để ghi phím), tương phản WCAG 2.2 AA ở cả hai giao diện, chịu được chuỗi dài hơn 40 %. | Hiến chương 5, 6, 11, NFR-051, NFR-057, NFR-058, DEC-007 |
| REQ-U09-25 | Ubiquitous | Cài đặt SHALL hoạt động hoàn toàn offline; SHALL không gửi giá trị cài đặt ra mạng (trừ dịch vụ tùy chọn do D0x quản lý theo đồng ý); `settings.json` SHALL không chứa dữ liệu ảnh hay danh sách tệp người dùng. | Hiến chương 1, NFR-046, NFR-048 |
| REQ-U09-26 | Ubiquitous | Mở Cài đặt SHALL không làm tăng RAM idle quá 10 MB sau khi đóng (mã Cài đặt tải lười) và SHALL không làm tăng thời gian khởi động. | NFR-015, Hiến chương 3.1 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U09-01** (REQ-U09-01, -02) — Given `settings.json` v1 mẫu (06 §7: `work_space: prophoto`, `tooltip.enabled:false`, `delay_ms:450`, `cache_max_gb:5`), When khởi động, Then tệp thành v2 hợp lệ schema: không có `color.work_space`, `tooltip.mode:"off"`, `delay_ms:400`, `cache.thumbs_max_gb:5`; có `settings.v1.bak`; kill tiến trình giữa lúc ghi 200 lần → tệp luôn là v1 hoặc v2 hoàn chỉnh.
  - Kiểm chứng: TC-UNIT-SET-001, TC-INT-SET-001
- **AC-U09-02** (REQ-U09-03) — Given `settings.json` có `performance.threads:"abc"` và `ui.font_scale:3`, When khởi động, Then 2 trường đó về default, các trường khác giữ, log có 2 dòng `warn` với path trường; Given JSON hỏng, Then tệp đổi tên `.corrupt-<ts>`, app chạy với default; Given `schema_version: 3`, Then app chạy với default và nội dung tệp không đổi sau khi thoát.
  - Kiểm chứng: TC-UNIT-SET-002
- **AC-U09-03** (REQ-U09-04, -05) — Given Thư viện mở, When `Ctrl+,`, Then Cài đặt hiện ≤ 300 ms ở mục gần nhất; đổi giao diện sang Sáng → token đổi ≤ 200 ms không reload; `Esc` → đóng, focus về phần tử trước; không có nút "Lưu".
  - Kiểm chứng: TC-E2E-SET-001, TC-E2E-019
- **AC-U09-04** (REQ-U09-06) — Given locale vi, When gõ "bo nho dem", Then mục "Bộ nhớ đệm" và các control liên quan hiện trong ≤ 100 ms; gõ "shortcut" (en keyword) cũng tìm thấy mục Phím tắt.
  - Kiểm chứng: TC-UNIT-SET-003
- **AC-U09-05** (REQ-U09-07) — Given registry có mục giả `test.section` order 50 và mục `updates` chưa có component, When mở Cài đặt, Then mục giả hiện đúng thứ tự, mục `updates` không hiện.
  - Kiểm chứng: TC-UNIT-SET-004
- **AC-U09-06** (REQ-U09-08) — Given cỡ chữ 150 %, 1366×768, locale en và pseudo-locale +40 %, When duyệt mọi mục, Then không có cắt chữ/tràn ngang (ảnh chụp so sánh), đổi ngôn ngữ ≤ 200 ms.
  - Kiểm chứng: TC-E2E-SET-002, TC-E2E-014
- **AC-U09-07** (REQ-U09-09) — Given máy 2 GPU (iGPU Intel + NVIDIA rời) và mock 1 adapter bị chặn, When mở Hiệu năng & GPU, Then liệt kê 3 dòng (gồm WARP) với VRAM, tier, driver; adapter đang dùng có dấu; adapter bị chặn hiện lý do và không chọn được; kết quả self-test U07 hiện (khi đã có); Vulkan chỉ hiện ở chế độ `advanced`.
  - Kiểm chứng: TC-INT-SET-002, TC-E2E-SET-003
- **AC-U09-08** (REQ-U09-10, -13) — Given ảnh 24MP đang mở với 30 thao tác chỉnh, When chuyển iGPU → GPU rời, Then ≤ 5 s (Tier B) ảnh được render lại trên adapter mới (`app_get_info.gpu` đổi), tham số/History nguyên vẹn, không restart; provider AI ở `follow_pipeline` chuyển theo.
  - Kiểm chứng: TC-PERF-SET-001, TC-INT-SET-003
- **AC-U09-09** (REQ-U09-11) — Given mock khởi tạo adapter thất bại `E_GPU_UNAVAILABLE`, When chọn adapter đó, Then ≤ 5 s quay về adapter cũ, toast lỗi có gợi ý driver + link `guide://12-cau-hoi-thuong-gap#faq-loi`, `settings.gpu.adapter` không đổi.
  - Kiểm chứng: TC-INT-SET-004
- **AC-U09-10** (REQ-U09-12) — Given vừa đổi backend sang Vulkan và mô phỏng crash khi khởi động 2 lần, When khởi động lần 3, Then chạy với `auto`/DX12, banner `common.safe_mode.gpu_reverted` giải thích, cài đặt Vulkan được hoàn nguyên; Given khởi động lại chạy đủ 60 s, Then cờ `pending_switch` bị xóa.
  - Kiểm chứng: TC-INT-SET-005
- **AC-U09-11** (REQ-U09-14) — Given Tier C iGPU, When đặt Chất lượng preview = Thấp, Then áp không restart và kéo slider giữ ≥ 30 FPS (đo P11); đổi luồng = 2 → `rayon` pool đổi kích thước trong ≤ 1 s; gợi ý RAM/VRAM hiện.
  - Kiểm chứng: TC-INT-SET-006, TC-PERF-SET-002
- **AC-U09-12** (REQ-U09-15, -16) — Given cache thumbnail 2,3 GB / giới hạn 2 GB và cache AI 600 MB, When mở mục Bộ nhớ đệm, Then số liệu hiện ≤ 500 ms; dọn LRU nền đưa thumbnail ≤ 1,8 GB; đặt giới hạn 0,5 GB hoặc 60 GB bị chặn với thông báo khoảng 1–50 GB; model và `faces.db` không nằm trong tổng cache.
  - Kiểm chứng: TC-INT-SET-007, TC-E2E-SET-004
- **AC-U09-13** (REQ-U09-17) — Given 3.000 thumbnail và 50 mask AI cache, When "Xóa tất cả cache", Then job trả `freedBytes` > 0, lưới vẫn cuộn ≥ 30 FPS trong lúc xóa, hash mọi sidecar/preset/model/settings trước = sau.
  - Kiểm chứng: TC-INT-SET-008, TC-E2E-019
- **AC-U09-14** (REQ-U09-18) — Given cache 1 GB ở `C:`, When chuyển sang `D:\Cache Ảnh\` (Unicode), Then job sao chép có tiến độ, xác minh, chuyển, xóa cũ; Given hủy giữa chừng hoặc đích không đủ chỗ, Then vị trí cũ còn nguyên dữ liệu và vẫn dùng được, đích không còn tệp dở.
  - Kiểm chứng: TC-INT-SET-009, TC-E2E-018
- **AC-U09-15** (REQ-U09-19, -25) — Given mục Lưu trữ, When xem, Then kiểu sidecar hiển thị chỉ đọc kèm giải thích; proxy ghi 0 kết nối mạng khi duyệt và đổi mọi cài đặt (D0x tắt); `settings.json` không chứa đường dẫn ảnh.
  - Kiểm chứng: TC-UNIT-SET-005, TC-E2E-016
- **AC-U09-16** (REQ-U09-20) — Given mục Phím tắt, When chọn bộ `lightroom`, Then phím theo `shortcuts.lightroom.json` có hiệu lực ngay trong module và trong bảng tra `?`, mọi `actionId` của bộ này có trong `shortcuts.default.json`; đổi `edit.undo` thêm `Ctrl+Alt+Z` → lưu `shortcuts.overrides`; "Đặt lại tất cả" → về mặc định.
  - Kiểm chứng: TC-UNIT-SET-006, TC-E2E-SET-005
- **AC-U09-17** (REQ-U09-21, -22) — Given `Ctrl+Shift+S` đang là Đồng bộ (`edit.sync`), When gán cho hành động khác cùng phạm vi, Then hộp xung đột nêu "Đồng bộ"; "Hủy" → không đổi; "Thay thế" → Đồng bộ không còn phím, kiểm tra xung đột = 0; gán `Esc`/`Alt+F4`/chỉ `Shift` → bị từ chối; gõ Telex "â" khi đang ghi → không ghi phím.
  - Kiểm chứng: TC-UNIT-SET-007, TC-E2E-SET-006
- **AC-U09-18** (REQ-U09-23) — Given tệp `.literaw-shortcuts.json` có 1 hành động không tồn tại và 1 xung đột, When nhập, Then hành động lạ bị bỏ kèm báo cáo; tệp có xung đột bị từ chối với chi tiết; xuất rồi nhập lại → cùng `overrides`.
  - Kiểm chứng: TC-UNIT-SET-008
- **AC-U09-19** (REQ-U09-24) — Given NVDA và chỉ bàn phím, When duyệt mọi mục và đổi một phím tắt, Then đọc được nhãn/giá trị, focus không lạc, axe 0 vi phạm nghiêm trọng (vi, en, tối, sáng); `i18n:check` + ESLint sạch cho `ui/src/lib/settings/**`.
  - Kiểm chứng: TC-E2E-SET-007, TC-E2E-021, TC-E2E-013
- **AC-U09-20** (REQ-U09-26) — Given app idle 60 s, When mở rồi đóng Cài đặt 10 lần, Then working set tăng ≤ 10 MB; khởi động không tải chunk Cài đặt.
  - Kiểm chứng: TC-PERF-SET-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Mở Cài đặt | ≤ 300 ms | E2E timing | TC-E2E-SET-001 |
| Áp thay đổi UI (theme, cỡ chữ, ngôn ngữ) | ≤ 200 ms | E2E timing | TC-E2E-SET-001 |
| Tìm kiếm cài đặt | ≤ 100 ms | unit bench | TC-UNIT-SET-003 |
| Đổi GPU/backend (gồm render lại) | ≤ 5 s Tier B; rollback ≤ 5 s | integration timing | TC-PERF-SET-001 |
| `cache_stats` | ≤ 500 ms (ước tính) | integration | TC-INT-SET-007 |
| Xóa cache 2 GB | không treo UI; ≤ 10 s SSD | integration | TC-INT-SET-008 |
| Di chuyển dữ liệu | thông lượng ≥ 80 % sao chép Explorer; hủy ≤ 2 s | integration | TC-INT-SET-009 |
| RAM sau mở/đóng Cài đặt | tăng ≤ 10 MB | perf | TC-PERF-SET-003 |
| Preview Thấp trên Tier C | ≥ 30 FPS khi kéo slider (đo bởi P11) | perf | TC-PERF-SET-002 |
| Độ chính xác màu | Không áp dụng (không đổi toán ảnh; working space cố định) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Bố cục:** trang toàn vùng chính (không phải dialog nhỏ) với điều hướng trái (`nav` + `aria-current`), nội dung phải nhóm theo thẻ; tiêu đề mục là landmark; thay đổi cần xác nhận dùng dialog U01.
- **Tool-leaf mới (4 trường):** `common.settings.theme`, `common.settings.font_scale`, `common.settings.canvas_bg`, `common.settings.search`, `common.settings.reset_section`, `common.settings.performance.gpu_adapter`, `common.settings.performance.gpu_backend`, `common.settings.performance.gpu_recheck`, `common.settings.cache.thumbs_limit`, `common.settings.cache.ai_limit`, `common.settings.cache.clear`, `common.settings.cache.clear_all`, `common.settings.paths.cache_dir`, `common.settings.paths.models_dir`, `common.settings.paths.presets_dir`, `common.settings.paths.logs_dir`, `common.settings.paths.sidecar_fallback`, `common.settings.shortcuts.preset`, `common.settings.shortcuts.assign`, `common.settings.shortcuts.reset_one`, `common.settings.shortcuts.reset_all`, `common.settings.shortcuts.import`, `common.settings.shortcuts.export`. Dùng lại (khai ở spec khác): `common.settings.language_picker`, `common.settings.tooltip_mode`, `common.settings.tooltip_delay` (F05), `common.settings.performance.{preview_quality,threads,max_sessions}` (P11 định nghĩa nội dung, T-U09-06 thêm vào locale), `common.settings.ai.*` (M02), `common.settings.history_persist` (P13, T-U09-15 thêm).
- **Chuỗi thường mới:** `common.settings.section.{general,hints,performance,ai,storage,shortcuts}` (mục khác do spec chủ thêm), `common.menu.file.settings`, `common.settings.search_empty`, `common.settings.theme_option.{dark,light,auto}`, `common.settings.canvas_bg_option.{dark,gray18,light}` (tách khỏi tool-leaf, như `ai_provider.*` của M02), `common.settings.gpu.{in_use,integrated,discrete,blocked_reason,switching,switched,rollback,tier}` (`{tier}`), `common.settings.cache.{usage,items,freed,estimate}` (ICU bytes/plural), `common.settings.paths.{move_confirm_title,move_confirm_body,moving,moved,move_failed,insufficient_space}`, `common.settings.sidecar.{kind_label,explain}`, `common.settings.shortcuts.{conflict_title,conflict_body,replace,reserved,press_keys,default_key_taken,import_report}`, `common.settings.shortcuts_preset.{literaw,lightroom}` ("LiteRAW" / "Kiểu trình RAW phổ biến"; en "Common RAW editor style"), `common.settings.reset_confirm`, `common.safe_mode.gpu_reverted`. Đã có trong `locales/*.json`: `common.settings.title`; ba chuỗi cũ chưa nơi nào dùng `common.settings.{theme,gpu,cache}` được thay (thành tool-leaf hoặc nhóm) ở T-U09-04/-14/-15.
- **Hướng dẫn:** guide `11-phim-tat` (thêm anchor `#tuy-chinh-phim-tat`), `12-cau-hoi-thuong-gap#faq-loi` (GPU/driver), `12-cau-hoi-thuong-gap#bo-nho-dem` (mới). Hai anchor mới do T-U09-12 thêm; trước đó key trỏ `11-phim-tat#bang-phim-tat`, `12-cau-hoi-thuong-gap#faq-chung`. Không dùng `01-bat-dau-nhanh#cai-dat` (mục đó nói về cài phần mềm).
- **Văn phong:** nêu hệ quả bằng ngôn ngữ thường ("Xóa bộ nhớ đệm không xóa chỉnh sửa của bạn; ảnh thu nhỏ sẽ được tạo lại khi cần").
- **A11y:** REQ-U09-24; ô ghi phím có hướng dẫn đọc màn hình "Nhấn tổ hợp phím, Esc để hủy".

## 7. Dữ liệu & hợp đồng
- `contracts/settings.schema.json` — schema v2 đầy đủ, chủ sở hữu từng khối.
- `contracts/settings_types.rs` — kiểu Rust nguồn sự thật (DEC-012), migration v1→v2.
- `contracts/ipc-settings.md` — `settings_get/set/reset/load_report`, `gpu_list_adapters`, `gpu_select`, `cache_stats`, `app_clear_cache` (mở rộng), `paths_move`, event `settings://changed`, trường chỉ đọc, thứ tự đổi GPU (`job://*`, DEC-030).
- `contracts/settings-sections.md` — registry mục, thứ tự, chủ sở hữu, từ khóa tìm kiếm.
- `contracts/shortcuts.lightroom.json` — bộ phím `lightroom` (overlay lên `shortcuts.default.json` của U01; bản sao trong mã: `LIGHTROOM_PRESET`).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** U01 (`ShortcutRegistry.applyOverrides`, dialog host, theme token đã merge; `UiSettings` ở T-U01-05), F05 (`setLocale`, cài đặt tooltip, `fold()`), P11 (`MemoryBudget`, thay đổi nóng chất lượng/luồng, `GpuContext` tái khởi tạo — P11 T-P11-14 device-lost path), M02 (`ProviderSelector`, cache AI, `ai.adapter`), U02 (`lib_cache_info`, dọn LRU), U07 (`app_gpu_selftest`, `onboarding.gpu` — không chặn phần còn lại), F06 (thư mục log, che đường dẫn), P13 (thư mục sidecar dự phòng), U08 (`faces.db` loại khỏi cache).
- **Rủi ro:** đổi GPU nóng làm rò VRAM/treo driver (RISK-005) → tái dùng đường device-lost của P11 (đã kiểm), timeout 5 s, rollback, safe mode (REQ-U09-12).
- **Rủi ro:** Vulkan trên Windows kém ổn định với một số driver → backend Vulkan chỉ hiện ở chế độ Chuyên sâu, gắn nhãn "thử nghiệm", không cam kết ngân sách §5 (Q-U09-02).
- **Rủi ro:** di chuyển dữ liệu sang ổ mạng/USB bị rút giữa chừng → sao chép trước, xóa sau, xác minh (REQ-U09-18).
- **Rủi ro:** phím tắt người dùng che phím mới ở bản cập nhật → lớp ghi đè chỉ lưu khác biệt; phím mới xung đột với ghi đè → hành động mới không được gán phím và có ghi chú trong mục Phím tắt (Q-U09-04).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-U09-01 (đã áp CHG-009, 2026-12-17) — Schema v2 (DEC-111 đề xuất): U09 sở hữu tệp, mỗi khối có spec chủ; bỏ `color.work_space` (DEC-019), `tooltip.mode` (F05), `cache.*` (DEC-042 + M02). Tech Lead duyệt và cập nhật 06_DATA_MODEL §7. — Tech Lead — S7
- [x] Q-U09-02 — Backend (DEC-112 đề xuất): DX12 mặc định, Vulkan chỉ ở Chuyên sâu ("thử nghiệm"), WARP hiển thị như adapter; cần kết quả spike F02/ADR-005 xác nhận Vulkan đạt ngân sách. — Tech Lead — S7 → **Chốt 2026-12-24 (CHG-0053):** theo DEC-112. DX12 mặc định và là backend duy nhất chịu ngân sách §5; Vulkan giữ vì FR-176 (M) yêu cầu, nhưng chỉ ở `advanced`, nhãn "thử nghiệm"; WARP là một dòng adapter. Chưa có số đo Vulkan trên Windows (F02 chỉ đo DX12) ⇒ T-U09-13 đo; không đạt thì mở CHG ẩn Vulkan.
- [x] Q-U09-03 (đã áp CHG-009, 2026-12-17) — AI dùng chung adapter pipeline mặc định (`follow_pipeline`, DEC-112) thay vì `performance.ai_provider` độc lập của M02 — M02 owner đồng ý? — AI/Retouch Engineer + Tech Lead — S7
- [x] Q-U09-04 — Phím tắt (DEC-113 đề xuất): danh sách phím dành riêng; bộ "Kiểu Lightroom" chỉ dùng phím công khai trong tài liệu Lightroom (không dùng tên thương hiệu trong UI — gọi "Kiểu Lightroom" có được không theo Hiến chương 9.3?); xử lý khi cập nhật thêm phím trùng ghi đè. — UX Lead + Legal — S7 → **Chốt 2026-12-24 (CHG-0053):** (a) phím dành riêng theo DEC-113, danh sách ở `reserved.ts` của U01; (b) nhãn UI **trung tính** "Kiểu trình RAW phổ biến", không lấy tên thương hiệu làm tên tính năng (Hiến chương 9.3); `lightroom` chỉ là id nội bộ; tooltip dài được mô tả "cho người đã quen Lightroom" như chuỗi `edit.mode.advanced` đã có; (c) ghi đè của người dùng thắng, hành động mới không nhận phím và có ghi chú (REQ-U01-28, đã merge); (d) `actionId` của bộ phím sửa khớp `shortcuts.default.json`, bỏ mục trùng mặc định.
- [x] Q-U09-05 (đã áp CHG-009, 2026-12-17) — Cache (DEC-114 đề xuất): hai giới hạn riêng (thumbnail 1–50 GB mặc định 2 GB; AI 0,5–20 GB mặc định 2 GB) thay vì một giới hạn tổng; NFR-020 nói "≤ 5 GB, đặt được 1–50 GB" cho cache nói chung. PM xác nhận. — PM + Tech Lead — S7
- [x] Q-U09-06 — Cho phép đổi thư mục log (FR-181) có mâu thuẫn với gói chẩn đoán F06 (đường dẫn cố định, che path)? Đề xuất cho đổi, F06 đọc từ cài đặt. — Tech Lead — S8 → **Chốt 2026-12-24 (CHG-0053):** **không cho đổi ở 1.0**, theo Q-F06-08 của SPEC-F06 (Approved) thay cho đề xuất ở đây: `paths.logs_dir` chỉ đọc, UI hiển thị đường dẫn, `paths_move` không có `logs`. F06 vẫn đọc trường này lúc khởi động (REQ-F06-19).
- [x] Q-U09-07 (đã áp CHG-009, 2026-12-17) — Command mới `gpu_list_adapters`, `gpu_select`, `cache_stats`, `paths_move`, `settings_reset`; `app_clear_cache.kind` thêm `'temp'`; chưa có trong 05_API_CONTRACTS §3. — Tech Lead — S7
- [x] Q-U09-08 — "Độ sáng nền" (FR-180) — 3 mức (tối/xám 18 %/sáng) đủ chưa, hay thanh trượt? — UX Lead — S8 → **Chốt 2026-12-24 (CHG-0053):** giữ **3 mức** (`dark|gray18|light`), khớp schema v2 trong 06_DATA_MODEL §7; thanh trượt hoãn sau 1.0.
