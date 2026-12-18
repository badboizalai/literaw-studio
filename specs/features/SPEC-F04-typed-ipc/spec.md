---
id: SPEC-F04
title: Typed IPC contracts (tauri-specta), error model, events, binary channels
status: Approved
version: 0.2
owner: Tech Lead (A) · Frontend/UX Engineer (R)
refs:
  fr: [FR-009, FR-139]
  us: [US-001]
  nfr: [NFR-004, NFR-044, NFR-062]
  adr: [ADR-002, ADR-003, ADR-008]
---
# SPEC-F04 — Hợp đồng IPC có kiểu (Typed IPC), mô hình lỗi, sự kiện, kênh nhị phân

> Thuật ngữ theo `docs/12-concepts-standards/01_CONCEPT_CLARITY.md` §2 (Develop, Sidecar, Preview vs Export…). Danh mục command chi tiết: `docs/07-engineering/05_API_CONTRACTS.md` (spec này định nghĩa **khung** và **quy tắc**; từng nhóm command do spec tính năng sở hữu, ví dụ P02 sở hữu `dev_set_params`, P13 sở hữu `dev_undo`).

## 1. Bối cảnh & mục tiêu
UI (Svelte 5, WebView2) và core Rust giao tiếp qua Tauri v2. Nếu kiểu TS viết tay, mỗi thay đổi Rust dễ làm UI lệch ngầm; nếu lỗi trả chuỗi Rust, UI không dịch được vi/en; nếu pixel đi qua JSON, slider không đạt 30 fps. Spec này chốt: (1) **một nguồn sự thật kiểu dữ liệu ở Rust**, sinh `bindings.ts` bằng `tauri-specta`/`specta`; (2) **mô hình lỗi đóng** `IpcError{code, messageKey…}` để UI dịch qua i18n; (3) **sự kiện có kiểu + version** để loại phản hồi cũ; (4) **khung job dài** (progress/terminal/cancel); (5) **kênh nhị phân** có header chuẩn. Người hưởng lợi: Frontend (không viết tay kiểu), Core (lỗi rõ ràng), QA (contract test tự động), người dùng (thông báo lỗi tiếng Việt có mã, UI không treo).

## 2. Phạm vi
- Trong phạm vi:
  - Quy ước khai báo command/event; công cụ `gen-contracts` sinh `ui/src/lib/ipc/bindings.ts` + `contracts/ipc-schema.json` snapshot; CI diff = 0.
  - `IpcError`, `ErrorCode` (enum đóng), ánh xạ `CoreError → IpcError`, bảng `error-codes.json`.
  - Lớp bảo vệ command (`ipc_guard`): bắt panic, đo thời gian, giới hạn kích thước payload, tracing span.
  - Khung job: `JobId`, `JobRegistry`, trạng thái `queued|running|paused|done|failed|cancelled`, sự kiện `job://progress|done|failed|cancelled|paused|queue-changed`, command `job_cancel`. (Giao diện/hàng đợi bền do U08 sở hữu; F04 chỉ cung cấp khung.)
  - Giao thức version: `paramsVersion` (u32) trên mutation & event; `apiVersion` handshake.
  - Kênh nhị phân `Channel` raw bytes + header khung; quy ước custom protocol `literaw://` (chỉ khung, handler cụ thể thuộc P11/U02/M01).
  - Lớp client TS `ui/src/lib/ipc/`: unwrap `Result`, `LiteRawError`, `throttleLatest`, bộ lọc version, mock `invoke` cho Vitest.
  - Tauri v2 capability/permission allowlist cho command của app.
- **Ngoài phạm vi (Out of scope):**
  - Nội dung nghiệp vụ từng command (thuộc spec tính năng: P01, P02, P13, U02…).
  - Đường preview frame (SharedBuffer/Mode B, Mode C) — thuộc SPEC-F02 + SPEC-P11; spec này chỉ cung cấp header khung chung.
  - Dịch thông điệp lỗi (nội dung) — SPEC-F05 cung cấp cơ chế + key; nội dung do Content/BA.
  - Telemetry/crash upload (SPEC-D06), logging (SPEC-F06 — spec này chỉ gọi API tracing).
  - IPC đa cửa sổ / multi-webview (Phase 5, ADR-005 bổ sung).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F04-01 | Ubiquitous | Hệ thống SHALL khai báo mọi command bằng `#[tauri::command]` (không thêm `#[specta::specta]` vì `tauri-specta 2.0.0-rc.30` đọc trực tiếp; đặt `pub` command trong module `ipc::commands`, không đặt ở crate root) và đăng ký qua `tauri_specta::Builder` (`collect_commands!`); kiểu TS cho command/event SHALL chỉ được sinh tự động, cấm viết tay. | 05_API_CONTRACTS §15, CLAUDE.md, CHG-010 |
| REQ-F04-02 | Event | WHEN job CI `contracts` chạy, hệ thống SHALL sinh lại `bindings.ts` và `ipc-schema.json`, và fail nếu `git diff --exit-code` ≠ 0. | TC-INT-IPC-002 |
| REQ-F04-03 | Ubiquitous | Mọi command SHALL trả `Result<T, IpcError>`; `IpcError` gồm `code: ErrorCode`, `messageKey: string`, `params?: Record<string,string\|number>`, `severity`, `recoverable: bool`, `detail?: string` (chỉ log, không hiển thị). | 01_ARCH §7, FR-009 |
| REQ-F04-04 | Unwanted | IF handler của command panic THEN hệ thống SHALL bắt bằng `catch_unwind`, ghi log (F06) và trả `IpcError{code:E_UNKNOWN, severity:error}`; panic SHALL không vượt biên IPC. | Constitution 12.1 |
| REQ-F04-05 | Ubiquitous | `ErrorCode` SHALL là enum đóng; mỗi biến thể SHALL có đúng một `messageKey` tồn tại trong `locales/vi.json` và `locales/en.json` (kiểm bằng CI). | I18N-P02, TC-UNIT-RAW-004 |
| REQ-F04-06 | Ubiquitous | Kiểu số nguyên 64-bit SHALL không đi qua IPC dưới dạng `number`; ID dùng `string`, bộ đếm dùng `u32` (hoặc `f64` có chặn < 2^53); `specta-typescript 0.0.16` mặc định fail khi gặp BigInt (`BigIntExportBehavior` đã gỡ), cấm gọi `dangerously_cast_bigints_to_number()`. | specta BigInt, CHG-010 |
| REQ-F04-07 | Event | WHEN một mutation thành công, hệ thống SHALL trả `{paramsVersion: u32}` tăng đơn điệu theo session; mọi event liên quan session SHALL mang `version`; client SHALL bỏ event có `version` < version hiện hành. | 05_API_CONTRACTS §1 |
| REQ-F04-08 | Ubiquitous | Payload command SHALL ≤ 64 KB và payload event SHALL ≤ 16 KB (JSON đã serialize); dữ liệu lớn hơn SHALL đi qua kênh nhị phân hoặc custom protocol. | 01_ARCH §6.1 |
| REQ-F04-09 | Unwanted | IF payload vượt giới hạn REQ-F04-08 THEN build debug SHALL `debug_assert!` fail và build release SHALL ghi `warn` kèm tên command/event (không cắt dữ liệu). | |
| REQ-F04-10 | Event | WHEN một command dài (> 100 ms dự kiến: export, batch, scan, AI, model download) được gọi, hệ thống SHALL trả `{jobId}` trong ≤ 20 ms và phát chuỗi `job://progress` kết thúc bằng **đúng một** sự kiện terminal `job://done` \| `job://failed` \| `job://cancelled`. | TC-INT-IPC-005, FR-139 |
| REQ-F04-11 | Event | WHEN `job_cancel{jobId}` (hoặc `exp_cancel`) được gọi, job SHALL dừng ≤ 200 ms và phát `job://cancelled`; tệp dở dang SHALL bị xóa. | TC-INT-IPC-007 |
| REQ-F04-12 | Ubiquitous | Dữ liệu nhị phân (histogram, thumbnail batch, mask preview) SHALL đi qua `tauri::ipc::Channel` (newtype `Bin` implement `IpcResponse` + `#[specta(type = Any)]`, là tham số top-level) dạng raw bytes với header khung 16 byte (magic, version, kind, flags, length); cấm base64 trong JSON. | P5 kiến trúc, TC-INT-IPC-008, CHG-010 |
| REQ-F04-13 | Event | WHEN UI khởi động, UI SHALL gọi `app_get_info` và so `apiVersion` (semver) với hằng số build; IF khác major THEN UI SHALL hiển thị lỗi chặn `E_API_VERSION` (i18n) và không gọi command khác. | TC-INT-IPC-011 |
| REQ-F04-14 | Ubiquitous | Capability Tauri v2 của cửa sổ chính SHALL chỉ cho phép các command app trong allowlist sinh từ `collect_commands!`; webview SHALL không có quyền plugin `fs` rộng hoặc `shell`. | NFR-044, TC-INT-IPC-009 |
| REQ-F04-15 | State | WHILE webview reload/khởi động lại, core SHALL giữ nguyên session đang mở; UI SHALL đồng bộ lại bằng `app_get_state` + `dev_get_params` và không mất chỉnh sửa. | TC-INT-IPC-010 |
| REQ-F04-16 | Unwanted | IF tham số command sai kiểu, thiếu, hoặc ngoài khoảng THEN hệ thống SHALL trả `E_INVALID_ARG` với `params{path, expected?, min?, max?}` và không panic (lỗi deserialize tham số của Tauri là chuỗi thuần; lớp TS wrapper ánh xạ sang `IpcError` mã `E_INVALID_ARG` — báo cáo spike ghi nháp `E_BAD_REQUEST`). | TC-INT-IPC-003, CHG-010 |
| REQ-F04-17 | Ubiquitous | Lớp client TS SHALL chuyển `IpcError` thành `LiteRawError` có `toMessage(t)` dịch theo locale hiện tại; không hiển thị `detail`. | TC-INT-IPC-004 |
| REQ-F04-18 | Ubiquitous | Client SHALL cung cấp `throttleLatest(fn, frame)` gửi tối đa 1 lời gọi/animation frame và luôn gửi giá trị cuối; core SHALL xử lý theo latest-wins (generation, SPEC-P02). | TC-INT-IPC-006, TC-UNIT-UI-002 |
| REQ-F04-19 | Optional | WHERE build debug hoặc cờ `diagnostics.verbose` bật, `ipc_guard` SHALL ghi span `ipc.command{name, ms, req_bytes, resp_bytes, ok}` mức debug. | NFR-065 |
| REQ-F04-20 | Ubiquitous | Thay đổi tương thích (thêm command/trường tùy chọn) SHALL tăng minor `apiVersion`; thay đổi phá vỡ SHALL tăng major + CHANGELOG + cập nhật `05_API_CONTRACTS.md` trong cùng PR. | 05_API_CONTRACTS §15 |
| REQ-F04-21 | Ubiquitous | Job SHALL có trạng thái `queued\|running\|paused\|done\|failed\|cancelled`; `JobKind` SHALL gồm `export.single`, `export.batch`, `batch.sync`, `batch.match`, `batch.autosync`, `batch.face_group`, `scan`, `ai`, `download`, `thumbnail`, `gpu.switch`, `cache.scan`, `cache.clear`, `paths.move`; khung SHALL phát thêm `job://paused{jobId, reason:'user'\|'disk'\|'permission'\|'conflict'}` và `job://queue-changed{JobQueueState}` (khi thêm/đổi thứ tự/đổi trạng thái); `job://progress` throttle ≤ 10/s giữ nguyên; `paused`/`queued` không phải terminal (REQ-F04-10 chỉ tính `done\|failed\|cancelled`). | CHG-008 §E, CHG-009 §B, DEC-030, DEC-049 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F04-01** (REQ-F04-01, REQ-F04-02)
  - Given repo sạch, When chạy `cargo run -p gen-contracts && git diff --exit-code`, Then exit code = 0; When đổi 1 trường của struct trả về mà không chạy gen, Then job CI `contracts` fail.
  - Kiểm chứng: TC-INT-IPC-002, TC-INT-IPC-001
- **AC-F04-02** (REQ-F04-03, REQ-F04-16)
  - Given command `dev_set_params`, When gửi `{patch:{tone:{shadows: 500}}}`, Then nhận `Err(IpcError{code:"E_INVALID_ARG", messageKey:"common.error.invalid_arg", params:{path:"tone.shadows", min:-100, max:100}})` và process không panic.
  - Kiểm chứng: TC-INT-IPC-003, TC-UNIT-IPC-001
- **AC-F04-03** (REQ-F04-04)
  - Given command debug `dev_debug_panic` (chỉ build test), When gọi, Then UI nhận `E_UNKNOWN`, app vẫn phản hồi `app_ping` ≤ 50 ms sau đó, log có 1 bản ghi `panic` (đã scrub theo F06).
  - Kiểm chứng: TC-UNIT-IPC-002
- **AC-F04-04** (REQ-F04-05)
  - Given danh sách `ErrorCode` (N biến thể), When chạy `pnpm i18n:check`, Then 100% `messageKey` có trong vi và en; xóa 1 key → check fail.
  - Kiểm chứng: TC-UNIT-IPC-004, TC-UNIT-RAW-004
- **AC-F04-05** (REQ-F04-06)
  - Given `ipc-schema.json`, When quét, Then không có kiểu `bigint`/`i64`/`u64` trong bindings (test fail nếu có).
  - Kiểm chứng: TC-UNIT-IPC-003
- **AC-F04-06** (REQ-F04-07)
  - Given UI ở `paramsVersion=10`, When core phát event `dev://params-changed{version:9}` (giả lập trễ), Then store UI không đổi; với `version:11` thì cập nhật.
  - Kiểm chứng: TC-UNIT-UI-004, TC-UNIT-IPC-005
- **AC-F04-07** (REQ-F04-08, REQ-F04-09, REQ-F04-12)
  - Given suite integration, When bắt toàn bộ lưu lượng IPC trong kịch bản mở ảnh → kéo slider 5 s → histogram → export, Then 0 chuỗi base64 > 64 KB trong JSON, 0 event > 16 KB, histogram nhận qua Channel với header `magic="LRAW"`, `kind=HISTOGRAM`.
  - Kiểm chứng: TC-INT-IPC-008, TC-UNIT-IPC-006
- **AC-F04-08** (REQ-F04-10)
  - Given job giả lập 50 bước, When chạy 100 lần với lỗi ngẫu nhiên/hủy ngẫu nhiên, Then mỗi `jobId` có đúng 1 terminal event, `jobId` trả về ≤ 20 ms (p95).
  - Kiểm chứng: TC-INT-IPC-005
- **AC-F04-09** (REQ-F04-11)
  - Given job export tile đang chạy, When `job_cancel`, Then `job://cancelled` đến ≤ 200 ms (p95, Tier B) và không còn file `.tmp` ở đích.
  - Kiểm chứng: TC-INT-IPC-007
- **AC-F04-10** (REQ-F04-13)
  - Given UI build `apiVersion=2.0.0` và core `1.4.0`, When khởi động, Then hiện hộp thoại `common.error.api_version` (vi/en) và không có lời gọi command nào ngoài `app_get_info`.
  - Kiểm chứng: TC-INT-IPC-011
- **AC-F04-11** (REQ-F04-14)
  - Given file `src-tauri/capabilities/main.json`, When audit, Then chỉ có permission `allow-<command>` cho command trong allowlist + plugin tối thiểu (dialog open/save, updater, single-instance); không có `fs:default`, `shell:*`.
  - Kiểm chứng: TC-INT-IPC-009
- **AC-F04-12** (REQ-F04-15)
  - Given ảnh đang mở với 20 chỉnh sửa, When reload webview (F5 trong debug / `location.reload()` test hook), Then UI hiển thị lại đúng `paramsVersion` và tham số, history count giữ nguyên.
  - Kiểm chứng: TC-INT-IPC-010
- **AC-F04-13** (REQ-F04-17)
  - Given locale `en`, When core trả `E_DECODE_CORRUPT`, Then toast hiển thị chuỗi en của `common.error.decode_corrupt`; đổi sang `vi` khi toast còn mở → chuỗi đổi sang vi.
  - Kiểm chứng: TC-INT-IPC-004
- **AC-F04-14** (REQ-F04-18)
  - Given kéo slider sinh 1000 sự kiện/s trong 2 s, When đếm, Then số lời gọi `dev_set_params` ≤ số animation frame (±2) và giá trị cuối cùng luôn được gửi; số render ≤ số frame.
  - Kiểm chứng: TC-UNIT-UI-002, TC-INT-IPC-006
- **AC-F04-16** (REQ-F04-21)
  - Given job `export.batch` xếp hàng với job khác đang chạy, When tạm dừng rồi tiếp tục, Then thứ tự event là `job://queue-changed` (queued) → `job://progress` → `job://paused{reason:'user'}` → `job://queue-changed` → `job://progress`…; mỗi `jobId` vẫn chỉ có đúng 1 terminal event; `progress` ≤ 10/s; `kind` chỉ nhận giá trị trong REQ-F04-21 (kiểm bằng `ipc-schema.json`).
  - Kiểm chứng: TC-INT-IPC-013
- **AC-F04-15** (REQ-F04-19, REQ-F04-20)
  - Given build debug, When gọi 1 command, Then log có span `ipc.command` với `ms`, `req_bytes`; Given PR thêm trường tùy chọn, Then `apiVersion` minor tăng (check script so `ipc-schema.json` cũ/mới).
  - Kiểm chứng: TC-UNIT-IPC-007

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Round-trip command nhỏ (`app_ping`) | p95 ≤ 1 ms, p99 ≤ 3 ms (Tier B, Windows/WebView2) | Vitest-in-webview harness 10.000 lần, `performance.now()` | TC-PERF-IPC-001 |
| Overhead `ipc_guard` (không gồm handler) | ≤ 20 µs/lời gọi | criterion (Rust) | TC-PERF-IPC-002 |
| Thông lượng Channel raw (gói 4 MB) | ≥ 200 MB/s | harness gửi 100 gói | TC-PERF-IPC-003 |
| Trả `jobId` | p95 ≤ 20 ms | integration timing | TC-INT-IPC-005 |
| Hủy job | p95 ≤ 200 ms | integration timing | TC-INT-IPC-007 |
| Sinh `bindings.ts` | ≤ 10 s CI (sau build) | thời gian job | — |
| Kích thước `bindings.ts` (gzip) | ≤ 40 KB khi 1.0 | CI artefact | — |
| Độ chính xác màu | Không áp dụng (không xử lý pixel) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới (prefix): `common.error.<code_snake>` cho mọi `ErrorCode` (ví dụ `E_DECODE_UNSUPPORTED_CAMERA` → `common.error.decode_unsupported_camera`); `common.error.api_version`. Quy tắc ánh xạ trong `contracts/error-codes.json`. 9 key `common.error.*` hiện có trong `locales/` được ánh xạ/đổi tên theo bảng (xem Q-F04-01).
- Tooltip key: không có control mới.
- Mục sổ hướng dẫn: `12-cau-hoi-thuong-gap#ma-loi` (bảng mã lỗi → cách xử lý) — nội dung do Content viết, spec này cung cấp danh sách mã.
- A11y: toast lỗi dùng `role="alert"` (do U01/U-toast hiện thực) — spec này chỉ cung cấp `severity` để chọn vai trò.

## 7. Dữ liệu & hợp đồng
- `contracts/ipc_types.rs` — phác thảo Rust: `IpcError`, `ErrorCode`, `Severity`, `JobId`, sự kiện job, `ipc_guard`, builder tauri-specta.
- `contracts/bindings.sketch.ts` — phác thảo TS sinh ra + lớp client (`LiteRawError`, `unwrap`, `throttleLatest`, `VersionGate`).
- `contracts/error-codes.json` — bảng mã lỗi → messageKey → severity → recoverable → nguồn (`CoreError` variant).
- `contracts/ipc-error.schema.json` — JSON Schema 2020-12 của `IpcError` (dùng cho contract test phía UI/mock).
- `contracts/binary-frames.md` — header khung nhị phân, `kind` registry, layout histogram/thumbnail/mask.
- `contracts/events.md` — danh mục event + payload + chủ sở hữu spec.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (workspace, CI); SPEC-F05 (key i18n + check); SPEC-F06 (tracing, panic report).
- Rủi ro: `tauri-specta 2.0.0-rc` & `specta rc` chưa ổn định (BOM #12) → ghim chính xác `=` trong `Cargo.toml` (`tauri-specta = "=2.0.0-rc.30"`, `specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"`), test snapshot `ipc-schema.json`; không nâng giữa sprint. `gen-contracts` liên kết Tauri nên Linux CI cần `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev` (CHG-010).
- Rủi ro (đã giải tỏa): tên event dạng `dev://preview-frame` đã xác nhận hoạt động qua `#[tauri_specta(event_name = "...")]` trong spike T-F04-01 (`spike/f04-specta`, CHG-010); bắt buộc khai báo `event_name` tường minh trên mọi struct event.
- Rủi ro: crate `tauri` trên crates.io đã lên 3.0-alpha → ghim `tauri = "2"` (2.13.1, PROJECT_BRIEF v0.2).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-F04-01 — Namespace `messageKey`: `05_API_CONTRACTS §2` dùng `error.<a>.<b>`, `03_I18N §3` có module `error`, còn `03_TOOLTIP_SYSTEM_SPEC §5` + `locales/*.json` thực tế dùng `common.error.<snake>` (9 key, tên khác mã: `raw_decode`, `ai_model_missing`…). Spec đề xuất `common.error.<code_snake>` + bảng đổi tên. — Tech Lead + UX Lead — trước Review (S1 tuần 1) → **Chốt 2026-12-17:** Theo đề xuất: `common.error.<code_snake>` + bảng đổi tên; sửa 05_API_CONTRACTS §2 và 03_I18N §3.
- [x] Q-F04-02 — Định dạng patch: `01_ARCH §6.1` ví dụ `{"path":"tone.exposure","value":…}` (và đường dẫn sai: exposure thuộc `exposure.ev`) vs `05_API_CONTRACTS §5` `JsonMergePatch`. Spec chọn JSON Merge Patch (RFC 7396). Cần sửa 01_ARCH. — Tech Lead — S1 → **Chốt 2026-12-17:** JSON Merge Patch (RFC 7396); sửa ví dụ 01_ARCH §6.1 (đường dẫn `exposure.ev`).
- [x] Q-F04-03 — Bổ sung vào `05_API_CONTRACTS`: mã `E_API_VERSION`; command `app_ping`, `app_get_state`, `job_cancel` (chung), `app_log_frontend` (F06), `dev_debug_*` (chỉ build test). — Tech Lead — S1 → **Chốt 2026-12-17:** Duyệt bổ sung vào 05_API_CONTRACTS: `E_API_VERSION`, `app_ping`, `app_get_state`, `job_cancel`, `app_log_frontend`, `dev_debug_*` (chỉ build test).
- [x] Q-F04-04 — tauri-specta có cho đặt tên event tùy ý (`dev://…`) không; nếu không, chấp nhận đổi quy ước tên event? — Tech Lead (spike T-F04-01) — S1 tuần 1 → **Chốt 2026-12-17:** Mặc định chấp nhận đổi quy ước tên event theo khả năng tauri-specta; spike T-F04-01 xác nhận, kết quả ghi `verification.md §6`. **Kết quả spike T-F04-01 (CHG-010, nhánh `spike/f04-specta`):** Xác nhận `#[tauri_specta(event_name = "dev://x")]` hoạt động; giữ nguyên quy ước `dev://...`, bắt buộc đặt `event_name` tường minh.
- [x] Q-F04-05 — Có cần `ts-rs` làm phương án lui khi tauri-specta rc phá vỡ? (ngoài BOM → license gate) — Tech Lead — trước Approved → **Chốt 2026-12-17:** Không thêm `ts-rs`; phương án lui là pin tauri-specta rc + bindings sinh sẵn đã commit. Nếu spike thất bại thì mở CHG riêng.
