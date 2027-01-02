---
id: PLAN-D06
spec: SPEC-D06
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D06

> Phạm vi v1 theo CHG-0110: đồng ý + báo lỗi. Thống kê sử dụng hoãn sau v1 (§2.5).

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.2 Opt-in, mặc định tắt, minh bạch | Đạt | REQ-D06-01..06, -17; không cấu hình nào đổi mặc định; không DSN ⇒ công tắc ẩn |
| 1.3 Ảnh không rời máy | Đạt | Envelope chỉ nhận trường của `crash-report.schema.json`; không có trường ảnh |
| 1.4 Log gửi đi không đường dẫn/PII | Đạt | Báo cáo đã che (F06) + thay mã băm + PiiGuard trước gửi; minidump che bản sao, tick riêng (giới hạn ở §6) |
| 3 Ngân sách | Đạt | Tắt = không khởi tạo; hộp thoại và trang nạp bằng `import()` (shell JS đã sát 250 KB) |
| 5 i18n | Đạt | Văn bản đồng ý/chính sách trong locales |
| 8 License | Đạt | `sentry` MIT (BOM #19), `default-features=false`; `reqwest`, `flate2`, `regex` đã có — chạy `cargo deny check` ở T-D06-07 |
| 10 Test-first | Đạt | Bộ test không-PII viết trước mã gửi (T-D06-01) |
| 11 A11y | Đạt | §6 spec |
| 12.1 | Đạt | Lỗi gửi không panic |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-core/src/settings/       # PrivacySettings: 4 trường mới; chặn settings_set
crates/literaw-telemetry/src/privacy/   # thuần: không mạng, không tauri, không literaw-core
  guard.rs            # PiiGuard (dùng chung mẫu với bundle.rs), scrub_minidump
  crash_envelope.rs   # báo cáo F06 -> envelope Sentry, session_envelope
crates/literaw-telemetry/src/crash.rs   # + CrashLedger::last_launch, delete_reports
crates/literaw-app/src/net/crash.rs     # CrashSender (reqwest blocking, như net/models.rs)
crates/literaw-app/src/privacy/         # ConsentStore, commands priv_*, tín hiệu phiên
ui/src/lib/privacy/                     # ConsentDialog, Transparency
ui/src/lib/settings/sections/Privacy.svelte
```
`ConsentStore` nằm ở `literaw-app` vì cần `SettingsStore` (literaw-core), còn `literaw-telemetry` không phụ thuộc `literaw-core`.

### 2.2 Luồng
```mermaid
flowchart LR
  OB["onboarding_finished / khởi động"] --> NP{"needsPrompt?"}
  NP -- có --> CD["ConsentDialog"] --> SC["priv_set_consent"]
  ST["Cài đặt → Quyền riêng tư"] --> SC
  SC --> LOG["consent-log.jsonl"] --> SET["SettingsStore::update_internal"]
  CN["CrashNotice F06: Gửi / Minh bạch dữ liệu"] --> G{"crash_allowed?"}
  G -- không --> ERR["E_CONSENT_REQUIRED / E_NETWORK_OFF"]
  G -- có --> EV["CrashEnvelope::build: <h:0>, scrub .dmp"] --> PG{"PiiGuard"}
  PG -- trùng --> KEEP["failed{pii_blocked}, giữ báo cáo"]
  PG -- sạch --> NET["CrashSender: gzip, POST tới host DSN, ≤ 3 lần"]
  NET --> DONE["dismiss + crash-sent.jsonl"]
```
- **Xem trước = byte gửi:** `event_id` suy ra tất định từ `id` báo cáo (blake3, 16 byte), envelope không có `sent_at`; `priv_crash_preview` và `priv_crash_send` cùng gọi `CrashEnvelope::build`.
- **PiiGuard:** tách hàm quét của `bundle.rs` (`has_pii`, whitelist khóa version/driver/build) ra dùng chung, không viết bản thứ hai. Giá trị runtime: home, username, `COMPUTERNAME`, tên 200 tệp mới nhất từ `LibraryIndex`; `lid`/`machine_hash` là `None` tới khi SPEC-D04 merge.
- **Mã băm đường dẫn:** `main.rs` đang tạo `Redactor` với salt toàn số 0, nên `<h:…>` của tên phổ biến dò ngược được. D06 thay mọi mã bằng `<h:0>` trước khi gửi, không phụ thuộc việc F06 thêm salt từng cài đặt; dạng này vẫn qua mẫu quét của F06.
- **Minidump:** đọc `.dmp` vào bộ nhớ (≤ 5 MB), ghi đè cùng độ dài để cấu trúc tệp không đổi, tệp gốc giữ nguyên.
- **Ngắt khi rút đồng ý:** body là `Read` bọc ngoài, hỏi `crash_allowed()` trước mỗi khối 16 KiB và trả lỗi khi bị rút.
- **Tín hiệu phiên:** đọc `CrashLedger::last_launch()` trước `record_start`; phiên không sạch là `crashed` nếu có báo cáo mới hơn lúc bắt đầu, ngược lại `abnormal`. Gửi ở luồng nền, lỗi thì bỏ.
- **DSN:** `option_env!("LITERAW_SENTRY_DSN")`, cùng kiểu `MODELS_HOST`; DSN hỏng ⇒ coi như vắng + `warn`. Test tiêm origin loopback như `HttpModelFetcher::new`.

### 2.3 Đồng ý (DEC-144)
- `POLICY_VERSION` hằng số semver trong app, đồng bộ với số phiên bản chính sách Legal duyệt; major tăng → hỏi lại.
- Hook: `onboarding_finished` (sự kiện `window` đã merge ở `SetupWizard.svelte`); người dùng đã thiết lập trước khi có D06 được hỏi ở lần khởi động kế. Không thay đổi 4 bước U07.
- `settings_set` không ghi được 4 trường đồng ý, nên không có đường nào bật gửi mà thiếu nhật ký.
- Thông báo crash F06: nút "Gửi" chỉ hiện khi đồng ý có hiệu lực (đã merge); chưa đồng ý và có DSN thì thêm liên kết mở mục Quyền riêng tư.

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Gửi khi người dùng bấm (chọn) | Khớp REQ-F06-10 và `CrashNotice.onSend` đã merge; xem trước được trước khi gửi |
| Tự gửi lúc khởi động khi đã đồng ý | Không có chỗ tick minidump; báo cáo có văn bản tự do đi mà chưa ai xem → loại |
| `sentry` với transport `reqwest` có sẵn | Client HTTP thứ hai, hàng đợi riêng không ngắt được khi rút đồng ý, guard không thấy byte cuối → chỉ dùng kiểu envelope |
| `sentry` đầy đủ integrations | Gửi breadcrumbs/HTTP/user ngầm → loại |
| Gửi minidump nguyên bản | Có đường dẫn và username trong module list/stack, trái Hiến chương 1.2 → che bản sao |
| Bước consent trong wizard U07 | Phá REQ-U07-03 (4 bước) → hộp thoại riêng sau wizard |

### 2.5 Thống kê sử dụng (hoãn sau v1)
Danh mục đóng, chỉ enum/bucket (DEC-147), outbox ≤ 200 sự kiện, `telemetry_id` xoay 90 ngày (DEC-145). `contracts/telemetry-event.schema.json` giữ thiết kế; không viết mã, không tạo `track()` rỗng ở v1. Mở lại cần: Q-21 đóng, endpoint `t.<domain>` (SPEC-D05), CHG mới.

## 3. Contracts
- v1: `contracts/consent-record.schema.json`, `contracts/privacy_types.rs`, `contracts/no-pii-test-plan.md`.
- Hoãn: `contracts/telemetry-event.schema.json`.
- Sinh lại khi làm: `SPEC-U09/contracts/settings.schema.json` (khối `privacy`, cho phép bởi CHG-0110), `SPEC-F04/contracts/ipc-schema.json`, `bindings.ts`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (viết trước) | Mặc định tắt; consent log; PiiGuard + proptest; che minidump; nội dung pháp lý locale | TC-UNIT-TEL-001, TC-UNIT-TEL-002, TC-UNIT-TEL-005, TC-UNIT-TEL-007 |
| Integration (proxy + mock loopback) | 0 kết nối khi tắt; rút đồng ý giữa chừng; DSN vắng, Air-gapped; crash envelope; phiên; minh bạch = byte gửi; xóa dữ liệu | TC-INT-TEL-001…007 |
| E2E | Hộp thoại sau wizard; minh bạch dữ liệu | TC-E2E-TEL-001, TC-E2E-TEL-002 |
| Thủ công | Legal duyệt văn bản; privacy review payload thực tế trên staging (IMP-SEC-002 "M privacy review") | verification §3, §5 |
| Hoãn sau v1 | Danh mục sự kiện, `telemetry_id`, gom lô, `track()` | TC-UNIT-TEL-003, TC-UNIT-TEL-004, TC-UNIT-TEL-006, TC-INT-TEL-008, TC-PERF-TEL-001 |

## 5. Rollout
- Build mặc định không có DSN: báo lỗi ẩn, v1 phát hành được mà không chờ Legal hay SPEC-D05.
- Beta/prod bật báo lỗi: đặt `LITERAW_SENTRY_DSN` trong workflow phát hành **sau khi** Legal ký verification §5 (Q-21) và privacy review đạt.
- Thêm trường vào payload = tăng `POLICY_VERSION` + cập nhật danh sách gửi + review Legal (không làm qua hotfix).

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Tên riêng lạ trong thông điệp panic/dòng log lọt qua guard | TB | Người dùng xem toàn văn và tự bấm gửi; báo cáo không tự đi |
| Minidump còn dữ liệu lạ trong stack sau khi che | TB | Tick riêng từng báo cáo, cảnh báo nói rõ; không tick = không gửi |
| PiiGuard dương tính giả (tên tệp ngắn trùng chữ thường) | TB | Chỉ so thành phần ≥ 3 ký tự, trên giá trị JSON không trên tên khóa; chặn an toàn hơn gửi, còn gói chẩn đoán thay thế |
| Crate `sentry` đổi kiểu envelope | Thấp | Ghim minor; chỉ `crash_envelope.rs` dùng |
| Legal hoặc SPEC-D05 chậm | Cao | DSN vắng ⇒ ẩn; NFR-031 khi đó chưa đo được |
