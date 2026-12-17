---
id: PLAN-D06
spec: SPEC-D06
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-D06

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.2 Opt-in, mặc định tắt, minh bạch | Đạt | REQ-D06-01..06, -17; không cấu hình nào đổi mặc định |
| 1.3 Ảnh không rời máy | Đạt | Danh mục đóng không có trường ảnh; PiiGuard chặn lô (REQ-D06-08/09) |
| 1.4 Log gửi đi không đường dẫn/PII | Đạt | Panic report đã che (F06) + PiiGuard lần 3 trước gửi |
| 3 Ngân sách | Đạt | Tắt = không khởi tạo; bật ≤ 2 MB |
| 5 i18n | Đạt | Văn bản đồng ý/chính sách trong locales |
| 8 License | Cần BOM | `sentry` MIT (BOM #19), `uuid` MIT/Apache, `flate2` MIT/Apache — Q-D06-03 |
| 10 Test-first | Đạt | Bộ test không-PII viết trước `track_*` (T-D06-01) |
| 11 A11y | Đạt | §6 spec |
| 12.1 | Đạt | Lỗi gửi không panic, không dialog |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-telemetry/          # crate của F06 (plan F06 §2.1) — thêm module, vẫn không phụ thuộc tauri
  src/privacy/consent.rs   # ConsentStore, policy_version, consent-log.jsonl
  src/privacy/catalog.rs   # enum Event v1 (sinh từ schema? → không: Rust là nguồn, schema sinh bằng schemars — DEC-012)
  src/privacy/outbox.rs    # Outbox (≤200, JSONL, purge theo purpose)
  src/privacy/guard.rs     # PiiGuard: mẫu F06 + giá trị nhạy cảm runtime
  src/privacy/id.rs        # TelemetryId (UUIDv4, xoay 90 ngày)
  src/privacy/crash_upload.rs  # CrashUploader (sentry envelope, chỉ transport)
crates/literaw-app/src/privacy/    # scheduler gửi (≤1/giờ), net, commands priv_*, hook sau wizard U07
ui/src/lib/privacy/                # ConsentDialog, PrivacySettings, TransparencyPage
```
### 2.2 Luồng
```mermaid
flowchart LR
  CS["call site: telemetry::track(Event::ExportDone{format, count_bucket, ms_bucket})"] --> G0{"consent.telemetry && !air_gapped && endpoint?"}
  G0 -- không --> X[return ngay ≤ 20 ns]
  G0 -- có --> V["validate (enum-only, schema v1)"] --> O["Outbox JSONL ≤ 200"]
  O --> S["Scheduler ≤ 1/giờ"] --> PG{"PiiGuard(bytes)"}
  PG -- trùng --> DROP[hủy lô + warn]
  PG -- sạch --> NET["literaw-app::net POST t.<domain>/v1/batch (gzip)"]
  CP["app://crash-pending (F06)"] --> G1{"consent.crash"}
  G1 -- có --> CU["CrashUploader: panic.json (+ .dmp nếu tick) → PiiGuard → sentry envelope"]
```
- **Enum-only bằng kiểu**: `Event` là enum Rust; thuộc tính là enum (`ExportFormat`, `Bucket`, `ToolId`, `CameraMake`…), không có `String` — PII không thể vào bằng API; schema JSON sinh từ kiểu bằng `schemars` và CI kiểm khớp `contracts/telemetry-event.schema.json`.
- `ToolId`/`PresetId` là enum sinh từ danh mục key i18n `tool-leaf` và preset chính thức (L04) lúc build; preset người dùng → `PresetId::UserDefined` (không tên).
- Bucket thời gian: `<100ms, <300, <1s, <3s, <10s, ≥10s`; số lượng: `1, 2–10, 11–50, 51–200, >200`; RAM: `≤8, ≤16, ≤32, >32 GB`.
- PiiGuard giá trị runtime: lấy từ `Redactor` (home, username), `COMPUTERNAME`, danh sách tên tệp ≤ 200 tệp gần nhất (thành phần ≥ 3 ký tự, bộ lọc Aho-Corasick), `lid`, `machine_hash`, `install_id_salt` hex.
- Crash: `sentry` crate `default-features = false`, features `["transport-reqwest-rustls"]` tương đương; tự dựng `Envelope` (event + attachment tùy chọn); context theo allowlist; `before_send` = PiiGuard.
### 2.3 Đồng ý (DEC-144)
- `policy_version` hằng số semver trong app (ví dụ `1.0.0`), đồng bộ với số phiên bản chính sách Legal duyệt; major tăng → hỏi lại.
- Hook: U07 phát `onboarding_finished` (event nội bộ) → nếu `consent_version=null` mở `ConsentDialog`; không thay đổi 4 bước U07.
- Thông báo crash của F06: khi `crash_reports=false` thêm liên kết "Bật gửi báo cáo lỗi…" mở Cài đặt (không modal).
### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Danh mục đóng, enum-only (chọn) | PII không thể biểu diễn; test được tĩnh |
| Scrub chuỗi tự do bằng regex | Luôn có lỗ (tên khách hàng không theo mẫu) → loại |
| `sentry` đầy đủ integrations | Gửi breadcrumbs/HTTP/user ngầm → loại; chỉ transport |
| Bước consent trong wizard U07 | Phá REQ-U07-03 (4 bước) → hộp thoại riêng sau wizard |
| ID cố định theo máy | Định danh lâu dài → UUIDv4 xoay 90 ngày |

## 3. Contracts
- `contracts/telemetry-event.schema.json`, `contracts/consent-record.schema.json`, `contracts/privacy_types.rs`, `contracts/no-pii-test-plan.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (viết trước) | Mặc định tắt; consent log; schema đóng + proptest không-PII; PiiGuard; TelemetryId; nội dung pháp lý locale | TC-UNIT-TEL-001…007 |
| Integration (proxy + mock) | 0 kết nối khi tắt; rút đồng ý giữa lô; lô ≤1/giờ, endpoint vắng, Air-gapped; crash envelope; phiên; minh bạch = byte gửi; xóa dữ liệu | TC-INT-TEL-001…007 |
| E2E | Hộp thoại sau wizard; trang minh bạch | TC-E2E-TEL-001, TC-E2E-TEL-002 |
| Perf | `track_*`, RAM | TC-PERF-TEL-001 |
| Thủ công | Legal duyệt văn bản; privacy review payload thực tế trên staging (IMP-SEC-002 "M privacy review") | verification §3 |

## 5. Rollout
- S9 Beta: báo lỗi bật được (staging/prod Sentry, D05); telemetry **ẩn** (REQ-D06-12) tới khi Q-21 + DEC-147 backend chốt.
- 1.0: bật endpoint telemetry nếu Legal duyệt; nếu không, giữ ẩn — không ảnh hưởng tính năng.
- Mọi thay đổi danh mục sự kiện = tăng `catalog_version` + cập nhật trang minh bạch + review Legal (thêm thuộc tính mới không được làm qua hotfix).

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Rò PII qua thuộc tính enum vô tình chứa tên người dùng (ToolId sinh sai) | Thấp | Enum sinh từ key i18n tĩnh; test so danh sách |
| PiiGuard dương tính giả (tên tệp ngắn trùng chữ thường) | TB | Chỉ so thành phần ≥ 3 ký tự, so trên giá trị JSON không trên tên khóa; hủy lô an toàn hơn gửi |
| Sentry crate đổi API envelope | Thấp | Ghim minor, wrapper mỏng `CrashUploader` |
| Văn bản pháp lý chậm | Cao | Beta chỉ báo lỗi với tester ký thỏa thuận; telemetry ẩn |
