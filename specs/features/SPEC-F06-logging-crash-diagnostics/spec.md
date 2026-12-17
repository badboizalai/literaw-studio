---
id: SPEC-F06
title: Logging/tracing, crash handler (minidumper + crash-handler), gói chẩn đoán
status: Approved
version: 0.2
owner: Tech Lead (A) · QA/Release Engineer (R)
refs:
  fr: [FR-193, FR-195, FR-196, FR-009]
  us: [US-113, US-114]
  nfr: [NFR-065, NFR-031, NFR-047, NFR-048, NFR-050, NFR-015]
  adr: [ADR-001]
---
# SPEC-F06 — Logging, tracing, crash handler, gói chẩn đoán

> Thuật ngữ: Concept Clarity §2–3 (Tin cậy: crash-free ≥ 99,5%; Bảo mật & riêng tư: 0 upload ảnh). Hiến chương Điều 1.2–1.4, 12.1. Kiến trúc: `01_ARCHITECTURE_OVERVIEW §6.4, §7, §8`; riêng tư: `07_SECURITY_PRIVACY_ARCH §6`.

## 1. Bối cảnh & mục tiêu
LiteRAW chạy C++ bên thứ ba (LibRaw, ONNX Runtime, driver GPU) trong cùng process; lỗi native sẽ làm tắt app mà không để lại dấu vết nếu không có crash handler. Team nhỏ cần **log có cấu trúc**, **báo cáo panic/crash cục bộ**, và **gói chẩn đoán 1 nhấn** để hỗ trợ beta 30–50 photographer — trong khi **không rò rỉ** đường dẫn/tên khách hàng/ảnh (Hiến chương 1.3–1.4, Luật 91/2025/QH15 — BLK-011). Spec này tạo nền quan sát cục bộ; việc **gửi** (Sentry/PostHog, consent UI) thuộc SPEC-D06.

## 2. Phạm vi
- Trong phạm vi:
  - Khởi tạo `tracing` subscriber: file JSON Lines xoay vòng, console (dev), mức log cấu hình; quy ước span/target.
  - Bộ che PII (`redact`): đường dẫn, tên tệp, tên người dùng Windows, email, IP; áp **khi ghi** và **lần hai khi đóng gói**.
  - Panic hook: báo cáo JSON cục bộ; tương tác với `ipc_guard` (SPEC-F04).
  - Crash native: `crash-handler` (client trong app) + `minidumper` (process giám sát cùng exe, cờ `--crash-monitor`) → minidump cục bộ.
  - Phát hiện crash lần trước khi khởi động; phát hiện crash lặp → **safe mode**.
  - Chuyển lỗi JS từ webview vào log (`app_log_frontend`).
  - Gói chẩn đoán zip: xem trước nội dung, đã che, giới hạn kích thước (FR-195, FR-196 phần cục bộ).
  - Dọn dẹp/giữ lại log & crash.
- **Ngoài phạm vi (Out of scope):**
  - Upload crash/telemetry, consent dialog, outbox `telemetry-outbox.jsonl`, release health (SPEC-D06; spec này chỉ cung cấp artefact + API).
  - Upload symbol (PDB) lên Sentry, ký số (SPEC-D02/D06).
  - Profiling tracy/puffin trong release (chỉ feature dev).
  - Cô lập AI/decode sang worker process (v1.1, 01_ARCH §6.4).
  - Trang "Minh bạch dữ liệu" đầy đủ (FR-196 thuộc D06); spec này chỉ cung cấp xem trước gói chẩn đoán.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F06-01 | Ubiquitous | Hệ thống SHALL ghi log bằng `tracing` vào thư mục log (mặc định `%LOCALAPPDATA%/LiteRAW/logs`, đổi qua `settings.paths.logs_dir` — REQ-F06-19) tệp `literaw-<yyyymmdd>-<n>.jsonl` (JSON Lines: `ts`, `level`, `target`, `span`, `fields`, `msg`), xoay vòng khi tệp đạt 10 MB, giữ tối đa 7 tệp và không quá 7 ngày (tổng ≤ 70 MB). | 01_ARCH §8, NFR-065 |
| REQ-F06-02 | Ubiquitous | Mức log mặc định SHALL là `info` (release) / `debug` (dev); cấu hình qua `settings.logging.level` hoặc biến `LITERAW_LOG` (cú pháp EnvFilter); chế độ "chẩn đoán chi tiết" (`debug`) SHALL tự tắt sau 24 giờ. | NFR-065 |
| REQ-F06-03 | Ubiquitous | Mọi giá trị đường dẫn, tên tệp, tên người dùng hệ điều hành, email, IP SHALL được che **trước khi ghi xuống đĩa**: thư mục home → `~`, thành phần thư mục khác → `<h:xxxxxxxx>` (blake3 rút gọn 8 hex có salt theo cài đặt), tên tệp → `<h:xxxxxxxx>.<ext>`, email/IP → `<redacted>`. | Constitution 1.4, NFR-048 |
| REQ-F06-04 | Ubiquitous | Mã ghi log SHALL dùng kiểu bọc `PathField`/`Redacted<T>` cho dữ liệu nhạy cảm; ngoài ra một bộ lọc regex ở tầng writer SHALL che các mẫu đường dẫn Windows/UNC/POSIX và email còn sót (phòng thủ hai lớp). | Constitution 1.4 |
| REQ-F06-05 | Ubiquitous | Writer log SHALL không chặn luồng gọi: hàng đợi có giới hạn 8 192 bản ghi xử lý bởi 1 luồng nền; khi đầy SHALL bỏ bản ghi mức ≤ debug trước và đếm `dropped` (ghi 1 dòng tổng kết mỗi phút). | 01_ARCH §5 (main thread ≤ 2 ms) |
| REQ-F06-06 | Unwanted | IF ghi log thất bại (đĩa đầy, mất quyền, thư mục bị xóa) THEN logger SHALL không panic, không làm treo app, thử tạo lại thư mục mỗi 30 s và tiếp tục ghi vào bộ đệm vòng 1 000 dòng trong RAM. | Constitution 12.1 |
| REQ-F06-07 | Event | WHEN một panic Rust xảy ra ở bất kỳ luồng nào, panic hook SHALL ghi `crash/<ts>-panic.json` (≤ 64 KB) gồm phiên bản, build, OS, GPU/driver, tên luồng, thông điệp + backtrace đã che, 50 dòng log gần nhất đã che; sau đó tiếp tục unwind (không abort) để biên IPC trả `E_UNKNOWN`. | 01_ARCH §6.4, REQ-F04-04 |
| REQ-F06-08 | Event | WHEN app khởi động bình thường, hệ thống SHALL khởi chạy process giám sát (`literaw.exe --crash-monitor <socket>`) và cài `crash-handler`; WHEN có crash native (access violation, stack overflow, abort, lỗi C++ không bắt) trong process chính, process giám sát SHALL ghi minidump `crash/<ts>.dmp` (chỉ stack + module + thread context, không heap) ≤ 5 MB. | FR-193, BOM #19 |
| REQ-F06-09 | Unwanted | IF process giám sát không khởi động được THEN app SHALL vẫn chạy, ghi `warn`, và dùng chế độ dự phòng ghi minidump trong-process (best-effort). | P7 Graceful degradation |
| REQ-F06-10 | Event | WHEN app khởi động và thư mục `crash/` có báo cáo chưa xử lý, UI SHALL hiển thị thông báo (i18n) cho phép: xem nội dung, tạo gói chẩn đoán, bỏ qua; gửi báo cáo chỉ hiện khi `privacy.crash_reports=true` (SPEC-D06). | FR-193, NFR-047 |
| REQ-F06-11 | Unwanted | IF ≥ 3 lần crash (panic chết luồng chính hoặc crash native) trong 10 phút khi khởi động/mở ảnh THEN lần khởi động kế tiếp SHALL vào **safe mode**: tắt GPU (CPU preview), không tự mở lại session, không nạp model AI, và hiển thị banner hướng dẫn. | Graceful degradation, NFR-031 |
| REQ-F06-12 | State | WHILE `privacy.crash_reports=false` và `privacy.telemetry=false`, hệ thống SHALL không mở bất kỳ kết nối mạng nào cho log/crash. | Constitution 1.2, NFR-047 |
| REQ-F06-13 | Event | WHEN người dùng chọn "Tạo gói chẩn đoán", hệ thống SHALL hiển thị danh sách tệp + nội dung văn bản sẽ đưa vào, rồi tạo `literaw-diagnostics-<ts>.zip` tại vị trí người dùng chọn gồm: `manifest.json`, `system.json`, `settings.redacted.json`, `logs/*.jsonl` (≤ 7 tệp gần nhất), `crash/*-panic.json`; minidump `.dmp` chỉ khi người dùng tick riêng (kèm cảnh báo). | FR-195, FR-196 |
| REQ-F06-14 | Ubiquitous | Gói chẩn đoán SHALL không chứa ảnh, thumbnail, sidecar, preset người dùng, license, tên tệp/đường dẫn chưa che; SHALL ≤ 20 MB (cắt log cũ nhất nếu vượt) và tạo xong ≤ 5 s. | Constitution 1.3–1.4, FR-195 |
| REQ-F06-15 | Event | WHEN webview phát lỗi JS (`window.onerror`, `unhandledrejection`) hoặc cảnh báo i18n thiếu key, UI SHALL gửi `app_log_frontend{level, message, stack?}` (giới hạn 20 bản ghi/phút, mỗi bản ≤ 4 KB) và core SHALL ghi với target `ui`. | REQ-F05-07 |
| REQ-F06-16 | Ubiquitous | Hệ thống SHALL dùng quy ước span: `ipc.command{name}`, `job{id,kind}`, `render{session,gen,quality}`, `node{id,level,cache}`, `decode{format}`, `sidecar.write`; span `node` SHALL đếm được số dispatch (phục vụ TC-INT-PIPE-013). | 01_ARCH §4, TC-INT-PIPE-013 |
| REQ-F06-17 | Ubiquitous | Thư mục `crash/` SHALL giữ tối đa 10 báo cáo và không quá 30 ngày; dọn dẹp khi khởi động. | NFR-065 |
| REQ-F06-19 | Ubiquitous | Thư mục log SHALL lấy từ `settings.paths.logs_dir` khi có (mặc định `%LOCALAPPDATA%\LiteRAW\logs`); che đường dẫn (REQ-F06-03) và gói chẩn đoán (REQ-F06-13) SHALL dùng đường dẫn thực tế đang hiệu lực. Thời điểm áp dụng khi đổi (nóng hay lần khởi động sau): xem Q-F06-08. | CHG-009 §D, DEC-114 |
| REQ-F06-18 | Optional | WHERE build dev với feature `tracy`, hệ thống SHALL thêm layer gửi span tới Tracy; build release SHALL không chứa layer này. | BOM #19 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F06-01** (REQ-F06-01, -17) — Given ghi liên tục 80 MB log giả lập, When kiểm thư mục, Then ≤ 7 tệp, mỗi tệp ≤ 10 MB (+1 bản ghi), mọi dòng là JSON hợp lệ; Given 12 báo cáo crash, When khởi động, Then còn 10 mới nhất.
  - Kiểm chứng: TC-UNIT-LOG-003, TC-UNIT-LOG-007
- **AC-F06-02** (REQ-F06-02) — Given `LITERAW_LOG=literaw_core=trace`, When chạy, Then có bản ghi trace của `literaw_core` và chỉ info cho crate khác; Given bật chẩn đoán chi tiết lúc T, When T+24h, Then mức về `info`.
  - Kiểm chứng: TC-UNIT-LOG-008
- **AC-F06-03** (REQ-F06-03, -04) — Given log chứa `C:\Users\Hạnh\Pictures\Cưới\Chị Lan.ARW`, `\\nas\khach\a.NEF`, `/home/minh/x.CR3`, `lan@example.com`, `192.168.1.5`, When đọc tệp log, Then không còn chuỗi `Hạnh`, `Chị Lan`, `khach`, `minh`, email, IP; đường dẫn thành `~\<h:…>\<h:…>\<h:…>.ARW`. Proptest 10 000 đường dẫn ngẫu nhiên Unicode: không chuỗi con nào của thành phần gốc dài ≥ 3 ký tự còn lại.
  - Kiểm chứng: TC-UNIT-LOG-001, TC-UNIT-LOG-002
- **AC-F06-04** (REQ-F06-05, -06) — Given writer bị chặn (đĩa giả lập treo 2 s), When luồng gọi ghi 100 000 bản ghi info, Then mỗi lời gọi ≤ 5 µs p99 và không treo; Given thư mục logs bị xóa, Then app không panic và tự tạo lại ≤ 30 s.
  - Kiểm chứng: TC-UNIT-LOG-004
- **AC-F06-05** (REQ-F06-07) — Given command test `dev_debug_crash{kind:"panic"}`, When gọi, Then tồn tại `crash/*-panic.json` hợp lệ theo `contracts/crash-report.schema.json`, không chứa đường dẫn chưa che, và app vẫn phản hồi.
  - Kiểm chứng: TC-UNIT-LOG-005
- **AC-F06-06** (REQ-F06-08, -09) — Given `dev_debug_crash{kind}` với kind ∈ {access_violation, stack_overflow, abort, cpp_throw (qua FFI test lib)}, When gọi trên Windows, Then process chính chết, tồn tại `crash/<ts>.dmp` ≤ 5 MB mở được bằng `minidump-stackwalk`/WinDbg với stack của luồng gây lỗi; Given không chạy được monitor, Then app vẫn chạy và log `warn`.
  - Kiểm chứng: TC-INT-LOG-001, TC-INT-LOG-002
- **AC-F06-07** (REQ-F06-10, -12) — Given có 1 minidump chưa xử lý và consent tắt, When khởi động, Then thông báo hiện (vi/en) không có nút "Gửi"; trong suốt phiên, proxy chặn mạng ghi nhận 0 kết nối từ app tới domain crash/telemetry.
  - Kiểm chứng: TC-INT-LOG-003, TC-INT-LOG-006
- **AC-F06-08** (REQ-F06-11) — Given 3 crash native trong 10 phút (giả lập), When khởi động lần 4, Then `app_get_state().safeMode=true`, GPU tắt, không mở lại session, banner hiển thị; khởi động sạch tiếp theo không crash → thoát safe mode.
  - Kiểm chứng: TC-INT-LOG-003
- **AC-F06-09** (REQ-F06-13, -14) — Given 7 tệp log, 2 panic report, 1 minidump, When tạo gói không tick minidump, Then zip chứa đúng danh sách trong manifest, không `.dmp`, không đuôi ảnh/`.literaw.json`/`.lic`, grep PII = 0, kích thước ≤ 20 MB, thời gian ≤ 5 s (Tier B).
  - Kiểm chứng: TC-INT-LOG-004, TC-INT-LOG-005
- **AC-F06-10** (REQ-F06-15) — Given UI ném 100 lỗi JS trong 1 phút, When kiểm log, Then 20 bản ghi target `ui` + 1 bản ghi tổng "đã bỏ 80".
  - Kiểm chứng: TC-UNIT-LOG-006
- **AC-F06-11** (REQ-F06-16) — Given render 1 lần với 5 node, When thu span bằng subscriber test, Then có đúng 5 span `node` với trường `cache=hit|miss`.
  - Kiểm chứng: TC-UNIT-LOG-009
- **AC-F06-13** (REQ-F06-19) — Given `paths.logs_dir` = thư mục tùy chọn, When khởi động và ghi log rồi tạo gói chẩn đoán, Then tệp log nằm ở thư mục đó, gói chứa đúng các tệp từ thư mục đó, đường dẫn trong log vẫn bị che; Given `logs_dir` vắng/null, Then dùng mặc định.
  - Kiểm chứng: TC-UNIT-LOG-011
- **AC-F06-12** (REQ-F06-18) — Given build release, When liệt kê ký hiệu/feature, Then không có `tracing_tracy`.
  - Kiểm chứng: TC-UNIT-LOG-010

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Chi phí ghi bản ghi info (đã bật) trên luồng gọi | ≤ 2 µs p50, ≤ 5 µs p99 | criterion | TC-PERF-LOG-001 |
| Bản ghi bị lọc (level tắt) | ≤ 20 ns | criterion | TC-PERF-LOG-001 |
| RSS process giám sát | ≤ 15 MB | Performance Counter, 60 s idle | TC-PERF-LOG-002 |
| RAM tăng do logging trong process chính | ≤ 8 MB | đo idle | TC-PERF-LOG-002 |
| Đóng góp vào RAM idle tổng (NFR-015 < 400 MB) | ≤ 25 MB (monitor + logging) | `bench/idle_ram` | TC-PERF-LOG-002 |
| CPU idle do logging | ≈ 0% (không polling) | đo 60 s | TC-PERF-LOG-002 |
| Minidump | ≤ 5 MB | kích thước tệp | TC-INT-LOG-001 |
| Gói chẩn đoán | ≤ 20 MB, ≤ 5 s | integration | TC-INT-LOG-005 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới: `common.crash.{title,body,view,create_bundle,dismiss,send}`, `common.safe_mode.{banner,exit}`, `common.diagnostics.{title,preview,include_minidump,include_minidump_warning,saved}`; tool-leaf (đủ 4 trường): `common.diagnostics.create_button`, `common.diagnostics.minidump_toggle`, `common.settings.log_level`.
- Mục sổ hướng dẫn: `12-cau-hoi-thuong-gap#gui-goi-chan-doan`, `12-cau-hoi-thuong-gap#che-do-an-toan` (Content bổ sung heading).
- Văn phong: không đổ lỗi; nói rõ "Ảnh của bạn không nằm trong gói này".
- A11y: hộp thoại có focus trap, Esc đóng, nút mặc định "Đóng".

## 7. Dữ liệu & hợp đồng
- `contracts/telemetry_types.rs` — API Rust: `init_logging`, `PathField`, `Redacted`, `Redactor`, panic hook, crash monitor, `DiagnosticsBundle`.
- `contracts/log-record.schema.json` — schema dòng JSONL.
- `contracts/crash-report.schema.json` — schema `*-panic.json` + metadata minidump sidecar `*.dmp.json`.
- `contracts/diagnostics-manifest.schema.json` — `manifest.json` trong zip.
- `contracts/redaction-rules.md` — quy tắc che + ví dụ + mẫu kiểm.
- IPC (SPEC-F04): `app_log_frontend`, `app_diagnostics_preview`, `app_diagnostics_create{destDir, includeMinidump}` (job), `app_crash_list`, `app_crash_dismiss`, `dev_debug_crash{kind}` (chỉ build test/dev), event `app://crash-pending`. Settings (U09): `logging.level`, `logging.verbose_until`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (workspace), SPEC-F04 (command/event), SPEC-F05 (key i18n). Tiêu thụ bởi: D06 (gửi), P02 (span node), F04 (`ipc_guard`).
- Rủi ro: minidump có thể chứa chuỗi đường dẫn trong bộ nhớ stack → mặc định **không** đưa vào gói; gửi chỉ qua D06 có consent (Q-F06-03).
- Rủi ro: process giám sát tăng RAM idle; stack overflow trên Windows cần xử lý bằng vectored exception handler + luồng riêng (crash-handler hỗ trợ).
- Rủi ro: crate nền ngoài BOM (`zip`, `tracing-appender` nếu dùng, `tracing-tracy`) → license gate (Q-F06-01).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-F06-01 — BOM §16 #19 chỉ liệt kê `tracing`, `minidumper+crash-handler`, `sentry`, `tracy`. Cần thêm: `tracing-subscriber` (đã có ở §13), `zip` (MIT, cho gói chẩn đoán), `tracing-tracy` (dev-only). Spec chọn tự viết writer xoay vòng (không dùng `tracing-appender` vì xoay theo kích thước 10 MB). — Tech Lead — S1 → **Chốt 2026-12-17:** Thêm vào BOM: `tracing-subscriber`, `zip` (MIT), `tracing-tracy` (dev-only); tự viết writer xoay vòng theo kích thước, không dùng `tracing-appender`.
- [x] Q-F06-02 — FR-195 "không chứa đường dẫn cá nhân **nếu người dùng chọn che**" mâu thuẫn Hiến chương 1.4; spec đặt che **bắt buộc**. Sửa FR-195 qua CHG. — PM + BA — trước Review → **Chốt 2026-12-17:** Che đường dẫn cá nhân là bắt buộc (Hiến chương 1.4); sửa FR-195 qua CHG.
- [x] Q-F06-03 — Minidump (stack memory) có được coi là dữ liệu cá nhân theo Luật 91/2025/QH15 + NĐ 356/2025? `NFR-050` và `07_SECURITY §6` vẫn dẫn NĐ 13/2023 (đã lỗi thời theo BLK-011). — Legal — trước Beta → **Chốt 2026-12-17:** Mặc định coi minidump là dữ liệu cá nhân: chỉ gửi khi người dùng đồng ý, scrub, theo Luật 91/2025/QH15 + NĐ 356/2025.
- [x] Q-F06-04 — "Xoay vòng 7 ngày, 10 MB" (01_ARCH §8): 10 MB/tệp hay tổng? Spec: 10 MB/tệp × 7 tệp. — Tech Lead — S1 → **Chốt 2026-12-17:** 10 MB/tệp × 7 tệp.
- [x] Q-F06-05 — Định nghĩa safe mode dùng chung với P11 (CPU fallback), M02 (không nạp AI), U07 (UX banner). Ngưỡng 3 crash/10 phút có hợp lý? — Tech Lead + UX — S2 → **Chốt 2026-12-17:** Safe mode dùng chung P11/M02/U07; ngưỡng mặc định 3 crash/10 phút.
- [x] Q-F06-06 — NFR-031 (crash-free sessions) đo qua Sentry release health chỉ với người opt-in → mẫu lệch; cần thêm thước đo nội bộ beta (đếm phiên kết thúc sạch cục bộ, người dùng tự gửi). — QA — trước Beta → **Chốt 2026-12-17:** Thêm thước đo nội bộ beta: đếm phiên kết thúc sạch cục bộ, người dùng tự gửi, bên cạnh Sentry opt-in.
- [x] Q-F06-07 — Salt của hash tên tệp: theo cài đặt (ổn định giữa các phiên để đối chiếu log) — chấp nhận rủi ro tấn công từ điển tên tệp phổ biến (`IMG_0001`)? — Tech Lead + Legal — S2 → **Chốt 2026-12-17:** Salt theo cài đặt, ổn định giữa các phiên; chấp nhận rủi ro từ điển tên tệp phổ biến (log chỉ lưu cục bộ).
- [x] Q-F06-08 — `paths.logs_dir` đổi: áp nóng (chuyển writer sang thư mục mới) hay lần khởi động sau? Lui (CHG-009): khóa `paths.logs_dir` ở 1.0, chỉ đọc. — Tech Lead (CHG-009 Q-U09-06) — S1 → **Chốt 2026-12-17:** Khóa `paths.logs_dir` chỉ đọc ở 1.0 (lui CHG-009); đổi thư mục áp dụng từ lần khởi động sau nếu mở sau này.
