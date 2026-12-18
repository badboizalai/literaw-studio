---
id: CHG-010
title: Kết quả spike T-F04-01 (tauri-specta) và T-F05-01 (Paraglide JS)
spec: SPEC-F04
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Frontend/UX Engineer (R)
---
# CHG-010 — Kết quả spike T-F04-01 (tauri-specta) và T-F05-01 (Paraglide JS)

> Nguồn quyết định: DEC-162 (spike T-F04-01 `tauri-specta`), DEC-163 (spike T-F05-01 Paraglide JS); liên quan ADR-008, Q-F04-04, Q-F05-03. Báo cáo spike gốc: nhánh `spike/f04-specta` (`spike/f04-specta/REPORT.md`) và nhánh `spike/f05-paraglide` (`spike/f05-paraglide/REPORT.md`) — cả hai không merge vào `main`. Spec đích: `SPEC-F04` (`spec.md`, `plan.md`, `tasks.md`, `verification.md`, `contracts/`), `SPEC-F05` (`plan.md`, `tasks.md`, `verification.md`). Tài liệu đích: `docs/04-architecture/adr/ADR-008-i18n-library.md`, `docs/13-open-source/01_OSS_CATALOG.md`, `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`.

## Vì sao
- Hai spike kiểm chứng kỹ thuật Sprint 1 đã hoàn tất:
  - **T-F04-01 (`spike/f04-specta`):** đánh giá `tauri-specta 2.0.0-rc.30` / `specta 2.0.0-rc.29` / `specta-typescript 0.0.16` trên `tauri 2.13.1`. Kết luận **GO**, nhưng nhiều chi tiết API khác với giả định ban đầu trong SPEC-F04: không còn `BigIntExportBehavior`, không dùng `#[specta::specta]`, `Channel<InvokeResponseBody>` không implement `specta::Type`, Tauri không tự bắt panic async, lỗi deserialize tham số là chuỗi thuần, `gen-contracts` cần thư viện hệ thống GTK/WebKit trên Linux CI.
  - **T-F05-01 (`spike/f05-paraglide`):** so sánh Paraglide JS 3.5.1 (phương án A) với i18next 27.2.13 + i18next-icu (phương án B) trên 767 key thật của `locales/{vi,en}.json`. Kết luận **chọn A (Paraglide JS 3.5.1)** — giữ quyết định ADR-008 — nhưng bắt buộc dùng `@inlang/plugin-icu1` + bước flatten build-time (cấm `plugin-i18next` vì làm hỏng `_short`/`_long`, cấm tải plugin từ CDN, phải escape ICU cho 2 key `{name}_{seq:3}`).
- Cần ghi nhận các ràng buộc thực nghiệm vào SPEC-F04, SPEC-F05, ADR-008, BOM và nhật ký quyết định để các task tiếp theo (T-F04-03/04/07/08, T-F05-05/06) triển khai nhất quán.

## Ảnh hưởng

### A. SPEC-F04 — Kết quả spike T-F04-01 (`spike/f04-specta`, GO)
- **Ghim phiên bản (BOM §10, §16):** `tauri = "2"` (2.13.1), `tauri-specta = "=2.0.0-rc.30"` (features `derive`, `typescript`), `specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"`.
- **Tên event `dev://x` (đóng Q-F04-04):** `#[derive(Event)] #[tauri_specta(event_name = "dev://x")]` biên dịch và emit/listen chạy đúng; phải đặt `event_name` tường minh trên mọi struct event (nếu thiếu sẽ suy từ tên struct). Giữ nguyên quy ước `dev://...`, không cần đổi tên.
- **BigInt / `u64`:** `BigIntExportBehavior` đã bị gỡ khỏi `specta-typescript 0.0.16`; hành vi mặc định là **default Fail** (trả `Err` khi export `u64`/`i64`/`usize`/`isize`/`i128`/`u128`). Cấm gọi `Builder::dangerously_cast_bigints_to_number()`.
- **Kênh nhị phân:** `Channel<InvokeResponseBody>` không implement `specta::Type` → dùng newtype `Bin` implement `tauri::ipc::IpcResponse` (trả `InvokeResponseBody::Raw`) với `#[specta(transparent)]` + `#[specta(type = Any)]`; `Channel` phải là tham số top-level của command.
- **Panic trong async command:** Tauri KHÔNG tự bắt panic (tokio task chết, promise phía webview không bao giờ settle) → `ipc_guard` với `futures::FutureExt::catch_unwind` + `AssertUnwindSafe` là bắt buộc cho mọi command (T-F04-03). Ghi chú thêm cho T-F04-03: đưa `IpcError.detail` của `CoreError::Other`/`Schema` qua `literaw_telemetry::redact_text` (đã merge ở PR #11).
- **Lỗi deserialize tham số:** Tauri trả chuỗi thuần (plain string), không phải `IpcError` và không chặn được trước handler → TS wrapper (`normalizeError` trong `client.ts`) ánh xạ lỗi chuỗi bị reject sang `IpcError` (`E_INVALID_ARG` trong enum đóng của SPEC-F04; báo cáo spike ghi nháp `E_BAD_REQUEST`).
- **Macro & cấu trúc module:** KHÔNG thêm `#[specta::specta]` (gây lỗi E0255 với `tauri-specta` 2.0.0-rc.30 vì macro đọc `#[tauri::command]` trực tiếp); `pub` command đặt trong module `ipc::commands` (không đặt ở crate root để tránh E0255 trên `__cmd__*`).
- **Chế độ xử lý lỗi & test:** Chọn `ErrorHandlingMode::Result` (mặc định `{status:"ok"|"error"}`) vs `Throw` trong T-F04-04 (phác thảo SPEC-F04 hướng về `Result`). Test IPC phía host dùng `tauri::test::get_ipc_response` với URL `tauri://localhost`.
- **Linux CI cho `gen-contracts`:** `gen-contracts` liên kết Tauri (`Builder::<Wry>` hoặc `MockRuntime` + feature `test`) → runner Linux CI cần cài `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev`.

### B. SPEC-F05 — Kết quả spike T-F05-01 (`spike/f05-paraglide`, chọn A: Paraglide JS 3.5.1)
- **Quyết định thư viện (đóng kiểm chứng Q-F05-03 / ADR-008):** giữ **Paraglide JS 3.5.1** (`@inlang/paraglide-js`), đáp ứng 5/5 tiêu chí trên 767 key thật; không kích hoạt phương án B (`i18next`).
- **Plugin & pipeline build:** dùng `@inlang/plugin-icu1` (1.3.12) + bước flatten build-time (`flatten.mjs`) từ `locales/*.json` lồng nhau (giữ JSON lồng làm nguồn chân lý, tái dùng logic flatten của `i18n-check`). **Cấm** `@inlang/plugin-i18next` vì tự tách hậu tố `_short`/`_long` thành context, làm sai quy ước `tooltip_short`/`tooltip_long`.
- **Chính sách phụ thuộc:** mọi plugin inlang cài từ npm và ghim phiên bản, trỏ đường dẫn cục bộ trong `modules`; **cấm** tải plugin từ CDN (`@latest`).
- **Dữ liệu locale hiện có:** 2 key chứa `{name}_{seq:3}` không hợp lệ cú pháp ICU (`export.file.naming.tooltip_long` và `batch.rename.pattern.tooltip_long`) → sửa escape `'{'name'}'_'{'seq:3'}'` trong T-F05-05 (và quy ước vào `i18n-check`).
- **Kích thước bundle:** tra động toàn bộ 767 key × 2 locale đạt 45,5 KB gzip (nhỏ hơn i18next + ICU: 66,3 KB gzip; nằm gọn trong ngân sách ≤ 120 KB ở 1.0).
- **ADR-008:** bổ sung ghi chú kết quả spike vào `docs/04-architecture/adr/ADR-008-i18n-library.md`.

## Delta yêu cầu

### ADDED
- Không thêm REQ mới (giữ ổn định toàn bộ REQ ID).

### MODIFIED
- **REQ-F04-01:** `#[tauri::command]` + `#[specta::specta]` → chỉ `#[tauri::command]` (bỏ `#[specta::specta]` để tránh E0255 ở `tauri-specta 2.0.0-rc.30`), đặt command trong module `ipc::commands` (không đặt ở crate root).
- **REQ-F04-06 (làm rõ cơ chế):** ghi rõ `specta-typescript 0.0.16` mặc định fail với BigInt (không còn `BigIntExportBehavior::Fail`); cấm gọi `dangerously_cast_bigints_to_number()`.
- **REQ-F04-12 (làm rõ kiểu):** kênh nhị phân dùng newtype `Bin` (`IpcResponse` + `#[specta(type = Any)]`) làm tham số top-level của command.
- **REQ-F04-16 (làm rõ biên):** lỗi deserialize tham số của Tauri là chuỗi thuần; TS wrapper ánh xạ sang `IpcError` (`E_INVALID_ARG`, spike ghi nháp `E_BAD_REQUEST`).
- *Lưu ý `SPEC-F05/spec.md`:* không có yêu cầu REQ nào mâu thuẫn với kết quả spike (REQ-F05-06 đã quy định ICU + escape `'{'`, ADR-008 giữ Paraglide); chỉ cập nhật `plan.md`, `tasks.md`, `verification.md` của SPEC-F05 và ADR-008.

### REMOVED
- Không xóa REQ nào.

## Rủi ro & phương án lui
- **`tauri-specta` vẫn ở bản RC (`=2.0.0-rc.30`):** ghim chính xác `=` trong `Cargo.toml`, kiểm snapshot `ipc-schema.json`; không nâng giữa sprint.
- **Linux CI thiếu thư viện GTK/WebKit cho `gen-contracts`:** cài `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev` trong workflow `contracts` (hoặc chạy trên runner có sẵn gói này).
- **Paraglide JS tra động làm mất tree-shaking:** bundle 45,5 KB gz cho 767 key × 2 locale chấp nhận được (< ngân sách 120 KB); nếu sau này vượt ngân sách, tách chunk guide/tooltip lazy theo locale hoặc chuyển phương án B (`i18next`) qua facade đã tách sẵn.

## Tasks
- `T-F04-01` — đánh dấu **Done** (nhánh `spike/f04-specta`).
- `T-F04-03` — giữ `ipc_guard` `catch_unwind` bắt buộc cho mọi command async; đưa `IpcError.detail` qua `literaw_telemetry::redact_text`.
- `T-F04-04` — ghim `tauri-specta =2.0.0-rc.30`, `specta =2.0.0-rc.29`, `specta-typescript =0.0.16`, default Fail BigInt, bỏ `#[specta::specta]`, đặt command trong `ipc::commands`, chọn `ErrorHandlingMode`, cài gói GTK/WebKit trên Linux CI.
- `T-F04-07` — dùng newtype `Bin` (`IpcResponse`, `#[specta(type = Any)]`) cho `Channel`.
- `T-F04-08` — ánh xạ lỗi deserialize chuỗi thuần sang `IpcError` (`E_INVALID_ARG`).
- `T-F05-01` — đánh dấu **Done** (nhánh `spike/f05-paraglide`).
- `T-F05-05` — escape ICU 2 key `export.file.naming.tooltip_long` và `batch.rename.pattern.tooltip_long`.
- `T-F05-06` — adapter Paraglide 3.5.1 + `@inlang/plugin-icu1` + bước flatten build-time, plugin npm-pinned cục bộ, không CDN, không `plugin-i18next`.

## Duyệt
PO đã ủy quyền duyệt CHG-010 cho phiên điều phối — **Approved & Merged** (2026-12-18).
PM: ủy quyền (2026-12-18)  Tech Lead: Approved (2026-12-18)
