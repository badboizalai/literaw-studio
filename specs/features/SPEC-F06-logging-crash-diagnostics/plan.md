---
id: PLAN-F06
spec: SPEC-F06
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F06

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.2 Opt-in | Đạt | Không mạng khi consent tắt (REQ-F06-12); gửi thuộc D06 |
| 1.3 Ảnh không rời máy | Đạt | Gói chẩn đoán loại trừ ảnh/sidecar/thumbnail |
| 1.4 Log không đường dẫn đầy đủ khi gửi | Đạt (mạnh hơn) | Che ngay khi ghi + lần hai khi đóng gói |
| 3.4 UI không treo | Đạt | Writer nền, hàng đợi giới hạn |
| 8 License | Cần BOM | `minidumper`/`crash-handler` MIT/Apache ✔ BOM; `zip` cần thêm (Q-F06-01) |
| 10 Test-first | Đạt | Redactor có proptest trước; crash test tự động trên Windows CI |
| 12.1 Không panic qua FFI/IPC | Đạt | Panic hook + `ipc_guard`; crash native → minidump |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-telemetry/   (crate mới, nhỏ; không phụ thuộc tauri)  — hoặc module literaw-app::telemetry (quyết định ở T-F06-03)
  redact.rs        # Redactor, PathField, Redacted<T>, regex fallback
  writer.rs        # RotatingJsonWriter (size 10MB × 7 file, 7 ngày), non-blocking queue
  init.rs          # init_logging(cfg) -> Guard
  panic.rs         # panic hook + ring buffer 50 dòng
  crash.rs         # CrashMonitor (server, --crash-monitor), CrashClient (crash-handler), safe-mode ledger
  bundle.rs        # DiagnosticsBundle builder + preview
crates/literaw-app/src/commands/diagnostics.rs  # IPC
ui/src/lib/diagnostics/*                         # dialog skeleton (UI đầy đủ ở U09)
```
Đề xuất **crate riêng `literaw-telemetry`** để core crates dùng `PathField` mà không phụ thuộc `literaw-app` (cập nhật `01_REPO_STRUCTURE` qua CHG; nếu TL từ chối → module trong `literaw-core::redact` + `literaw-app::telemetry`).

### 2.2 Luồng log
```mermaid
flowchart LR
  C["call site: info!(path = %PathField(&p), ...)"] --> L["tracing Registry + EnvFilter"]
  L --> J["JsonLayer (fmt::layer().json())"]
  J --> RX["RedactingMakeWriter (regex lần 2)"]
  RX --> Q["bounded channel 8192"]
  Q --> W["writer thread: RotatingJsonWriter\n(size 10MB, keep 7, age 7d)"]
  L --> RB["RingBufferLayer (1000 dòng, đã che) — cho panic report & fallback"]
  L -.dev.-> CON["console pretty (debug build)"]
  L -.feature tracy.-> TR["tracing-tracy"]
```
- `PathField(&Path)`: `Display` xuất dạng đã che bằng `Redactor` toàn cục (khởi tạo với `home_dir`, `username`, `salt` từ `settings.install_id_salt` — 16 byte ngẫu nhiên tạo lần đầu, không gửi đi).
- Regex lần 2 (writer): `(?i)\b[a-z]:\\[^\s"']+`, `\\\\[^\s"']+` (UNC), `/(home|Users|mnt)/[^\s"']+`, email `[\w.+-]+@[\w-]+\.[\w.]+`, IPv4/IPv6 → che bằng cùng `Redactor`.
- Hàng đợi: `crossbeam-channel::bounded(8192)`; `try_send`; khi `Full` và level ≤ debug → drop; level ≥ info → chờ tối đa 1 ms rồi drop + đếm.
- Xoay vòng: khi `bytes_written + len > 10 MB` → mở tệp mới `-<n+1>`; khởi động: xóa tệp ngoài top-7 mới nhất hoặc > 7 ngày.

### 2.3 Panic & crash
```mermaid
sequenceDiagram
  participant M as literaw.exe (main)
  participant W as literaw.exe --crash-monitor
  M->>W: spawn (stdin pipe giữ sống) + socket name
  M->>M: crash_handler::CrashHandler::attach(handler -> minidumper::Client::request_dump)
  Note over M: panic Rust: hook ghi *-panic.json (không cần W), tiếp tục unwind
  Note over M: crash native (SEH/VEH, abort, stack overflow)
  M->>W: request_dump(crash_context)
  W->>W: minidump-writer -> crash/<ts>.dmp (+ <ts>.dmp.json metadata)
  W-->>M: ack (M thoát)
  Note over W: W thoát khi pipe M đóng
```
- Minidump kiểu tối giản: thread list + stack + module list + exception; không full memory. `<ts>.dmp.json` sidecar: version, build, gpu, exception code (không đường dẫn).
- Panic hook: `std::panic::set_hook` gọi hook mặc định (debug) + ghi báo cáo; backtrace `std::backtrace::Backtrace::force_capture()` (symbol cục bộ nếu có PDB; release không kèm PDB → địa chỉ + module offset).
- **Safe-mode ledger**: `crash/ledger.json` `{starts:[{ts, clean_exit:bool}]}`; đánh dấu `clean_exit=true` khi thoát bình thường; khởi động đọc ledger: ≥ 3 lần không sạch trong 10 phút → `safe_mode=true` (cờ phát qua `app_get_state`, P11/M02 đọc).
- Panic trong luồng nền không làm chết app: luồng worker có `catch_unwind` ở vòng lặp (P02/F04 chịu trách nhiệm ở biên của mình).

### 2.4 Gói chẩn đoán
- `preview()` → danh sách `{path_in_zip, bytes, kind, text_preview (≤ 4 KB đầu, đã che)}`; `create(dest, include_minidump)` chạy như job (F04) với progress.
- `system.json`: version, build, OS build, CPU, RAM bucket, GPU adapter/driver, backend, wgpu limits tóm tắt, ai providers, locale, safe_mode, độ dài hàng đợi dropped.
- `settings.redacted.json`: settings với mọi trường đường dẫn qua Redactor; loại bỏ `license`, `privacy.consent_version` giữ nguyên.
- Lần che thứ hai: stream từng dòng qua regex; tệp nhị phân (`.dmp`) không che được → chỉ khi tick (cảnh báo).
- Giới hạn 20 MB: thêm log từ mới → cũ đến khi chạm ngưỡng. Nén `zip` deflate.

### 2.5 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| `minidumper` + `crash-handler` out-of-process (chọn, BOM #19) | Bắt được stack overflow/heap corruption tin cậy |
| Chỉ panic hook | Không bắt crash C++/driver |
| `sentry` native (crashpad) | Kéo crashpad C++ lớn, gửi mạng — không phù hợp mặc định offline |
| `tracing-appender` | Chỉ xoay theo thời gian; cần size-based → tự viết (~150 dòng) |
| Che đường dẫn chỉ lúc đóng gói | Rủi ro rò khi người dùng gửi tệp log thủ công → che ngay khi ghi |

## 3. Contracts
- Rust API: `contracts/telemetry_types.rs`
- JSON Schema: `contracts/log-record.schema.json`, `contracts/crash-report.schema.json`, `contracts/diagnostics-manifest.schema.json`
- Quy tắc che: `contracts/redaction-rules.md`
- IPC: liệt kê ở spec §7 (đăng ký theo SPEC-F04).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | Redactor: bảng ví dụ (Windows, UNC, POSIX, Unicode tiếng Việt, khoảng trắng, > 260 ký tự) + proptest 10 000 đường dẫn; regex lần 2 | TC-UNIT-LOG-001, TC-UNIT-LOG-002 |
| Unit | Writer xoay vòng/giữ lại; hàng đợi không chặn; lỗi đĩa; EnvFilter; verbose 24h (clock giả); rate-limit frontend; span node; feature tracy vắng trong release; retention crash | TC-UNIT-LOG-003…010 |
| Unit | Panic hook ghi report hợp lệ schema | TC-UNIT-LOG-005 |
| Integration (Windows CI) | Crash thật 4 loại → minidump; monitor không chạy → fallback; crash-pending + safe mode; gói chẩn đoán nội dung/PII/kích thước/thời gian; 0 kết nối mạng khi consent tắt | TC-INT-LOG-001…006 |
| Perf | chi phí ghi log; RSS monitor; RAM idle đóng góp | TC-PERF-LOG-001, TC-PERF-LOG-002 |
| Thủ công | Mở minidump bằng WinDbg/`minidump-stackwalk` với PDB từ CI (QA checklist) | ghi trong verification |
Test crash dùng command `dev_debug_crash` chỉ biên dịch khi `cfg(any(test, feature = "debug-commands"))`; CI kiểm release không có ký hiệu này.

## 5. Rollout
- Bật từ build đầu tiên (Phase 1). Safe mode chỉ kích hoạt khi P11 có CPU fallback; trước đó safe mode = không tự mở session + không nạp AI.
- `install_id_salt` sinh lần đầu, lưu `settings.json` (U09/IO-006).

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| crash-handler/minidumper hành vi trên Windows ARM/ Win10 cũ | Thấp | Chỉ x64; test Win10 22H2 + Win11 trên CI/VM |
| Monitor process bị AV chặn/nhầm | TB | Cùng exe đã ký (D02); tên tham số rõ ràng; fallback in-process |
| Regex che quá tay làm log khó đọc | Thấp | Che có hash ổn định → vẫn đối chiếu được giữa các dòng |
| Rò PII qua `Debug` của struct | TB | Lint review: cấm `?path`/`%path.display()` thô — rule clippy `disallowed_methods` cho `Path::display` trong macro log (custom lint đơn giản bằng grep CI) |
