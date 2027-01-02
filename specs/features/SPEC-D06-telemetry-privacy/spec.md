---
id: SPEC-D06
title: Telemetry & báo cáo crash opt-in, đồng ý, minh bạch dữ liệu, tuân thủ quyền riêng tư
status: Approved
version: 0.2
owner: Tech Lead (A) · QA/Release Engineer (R) · Frontend (R — UI) · Legal (C — Luật 91/2025, chính sách) · PM (C — danh mục sự kiện)
refs:
  fr: [FR-193, FR-194, FR-196]
  us: [US-113]
  nfr: [NFR-046, NFR-047, NFR-048, NFR-049, NFR-050, NFR-031]
  adr: [ADR-010]
  risk: [RISK-013]
  blk: [BLK-011, BLK-005]
  imp: [IMP-SEC-002, IMP-UI-018, IMP-UI-019, IMP-QA-005]
---
# SPEC-D06 — Telemetry opt-in + quyền riêng tư

> Hiến chương Điều 1.2 (telemetry/crash **opt-in, mặc định tắt**, nội dung minh bạch, không gửi ảnh/metadata ảnh/đường dẫn), 1.3, 1.4; CLAUDE.md quy tắc 7 ("không gửi dữ liệu ảnh ra mạng; không thêm telemetry mặc định bật"). Pháp lý: **Luật Bảo vệ dữ liệu cá nhân 91/2025/QH15** (hiệu lực 01/01/2026) + **NĐ 356/2025/NĐ-CP** thay NĐ 13/2023 (BLK-011, DEC-026, STD-D01/D02); Luật An ninh mạng 116/2025/QH15 (STD-D03, chờ nghị định). Nguồn: `04-architecture/07_SECURITY_PRIVACY_ARCH.md` §6, `09-devops/05_OBSERVABILITY.md`, `11-legal/02_PRIVACY_POLICY_DRAFT.md`, SPEC-F06 (log/crash cục bộ, bộ che PII). Quyết định: DEC-144..DEC-148. Duyệt và thu phạm vi v1: **CHG-0110**.

## 1. Bối cảnh & mục tiêu
SPEC-F06 tạo log, panic report, minidump và gói chẩn đoán **cục bộ**, đã che PII, và cam kết 0 kết nối khi chưa đồng ý (REQ-F06-12). Spec này thêm phần **gửi có đồng ý**.

**Phạm vi v1 (CHG-0110): chỉ báo lỗi.** (1) Hộp thoại đồng ý và mục Cài đặt, mặc định **không**; (2) gửi crash report lên Sentry khi người dùng bấm "Gửi" (JSON đã che; minidump chỉ khi tick riêng); (3) tín hiệu phiên không ID để đo crash-free (NFR-031); (4) "Minh bạch dữ liệu" hiển thị đúng byte sẽ gửi (FR-196); (5) rút đồng ý, xóa dữ liệu.

**Hoãn sau v1:** thống kê sử dụng (danh mục sự kiện đóng, outbox, `telemetry_id`), vì chưa có endpoint và Q-21 chưa đóng. Thiết kế được giữ để mở lại. Dù ở phạm vi nào, hệ thống **không bao giờ** gửi ảnh, khuôn mặt, đường dẫn, tên tệp, EXIF hay định danh liên kết được với người mua.

## 2. Phạm vi
- Trong phạm vi v1:
  - Hộp thoại đồng ý một lần (sau wizard U07, không phải bước wizard — DEC-144); mục Cài đặt → Quyền riêng tư (registry U09, `id = privacy`, `order = 80`); trường `privacy.*` và nhật ký đồng ý cục bộ.
  - Gửi crash: đọc artefact F06, che lần 3 + `PiiGuard`, dựng envelope bằng kiểu của crate `sentry` (`default-features=false`), gửi bằng `literaw-app::net` (DEC-148).
  - Tín hiệu phiên tổng hợp, không ID.
  - "Minh bạch dữ liệu" (FR-196), "Xóa dữ liệu của tôi", liên kết chính sách riêng tư vi/en (văn bản do Legal duyệt).
  - Test "không PII trong payload" (unit/property + integration với mock và proxy đếm).
- **Hoãn sau v1 (CHG-0110; giữ ID để truy vết, mở lại qua CHG khi Q-21 đóng và có endpoint):**
  - Danh mục sự kiện đóng, `track()`, outbox, gửi theo lô, `telemetry_id` (`REQ-D06-07`, `REQ-D06-10`, `REQ-D06-11`, `AC-D06-04`, `AC-D06-06`, `T-D06-02`, `T-D06-05`); phần thống kê của FR-194.
  - Yêu cầu xóa phía máy chủ theo `telemetry_id`; command `priv_get_catalog`, `priv_reset_id`; `raw_make` trong context crash.
- **Ngoài phạm vi (Out of scope):**
  - Log/crash/gói chẩn đoán cục bộ, bộ che `Redactor` (SPEC-F06 — tái sử dụng).
  - Hạ tầng Sentry/PostHog/proxy `t.<domain>` (SPEC-D05).
  - Update check (SPEC-D03 — mặc định bật theo 07_SEC §6, không chứa ID), kích hoạt license (SPEC-D04).
  - Upload symbol PDB (release pipeline D02/D03), dashboard/alert (D05).
  - Nội dung pháp lý chính sách riêng tư (Legal sở hữu `11-legal/02`); spec chỉ định chỗ hiển thị + key.
  - Bất kỳ dữ liệu khuôn mặt (landmark, mask, embedding) — cấm tuyệt đối (07_SEC §6, NFR-049), không có tùy chọn.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D06-01 | Ubiquitous | Cài đặt mặc định SHALL là `privacy.telemetry=false`, `privacy.crash_reports=false`, `privacy.consent_version=null`; build nào (dev/beta/prod) cũng SHALL không có cờ, biến môi trường hay cấu hình nhúng làm thay đổi mặc định này. Đồng ý chỉ có hiệu lực khi công tắc bật **và** `consent_version` cùng major với `POLICY_VERSION`; `settings.json` bị sửa tay thiếu điều kiện này SHALL được coi là tắt. | Constitution 1.2, CLAUDE.md quy tắc 7, NFR-047 |
| REQ-D06-02 | State | WHILE không mục đích nào có đồng ý hiệu lực, hệ thống SHALL không khởi tạo HTTP client báo lỗi, không tạo tệp outbox và không mở kết nối nào tới host báo lỗi/telemetry. | REQ-F06-12, NFR-047 |
| REQ-D06-03 | Event | WHEN wizard U07 đóng (`onboarding_finished`, hoàn tất hoặc bỏ qua), hoặc app khởi động với `setupVersion` khác `null`, và `needsPrompt = true` (có ít nhất một mục đích khả dụng theo REQ-D06-12 và `consent_version = null` hoặc thuộc trường hợp REQ-D06-06), hệ thống SHALL hiển thị hộp thoại "Quyền riêng tư" với công tắc cho từng mục đích khả dụng, **tất cả tắt**, tóm tắt dữ liệu gửi/không gửi, liên kết chính sách. Nút mặc định "Để sau" và `Esc` giữ tắt. Đóng hộp thoại bằng cách nào cũng SHALL ghi `consent_version = POLICY_VERSION` để chỉ hiện 1 lần. Khi app được mở kèm tệp, hộp thoại SHALL hoãn tới lần khởi động sau. | DEC-144, 05_OBS §7, FR-194, REQ-U07-02 |
| REQ-D06-04 | Event | WHEN người dùng bật/tắt một công tắc (hộp thoại hoặc Cài đặt), hệ thống SHALL lưu `privacy.*` nguyên tử, ghi bản ghi đồng ý cục bộ `{purpose, granted, policy_version, at, ui_locale, source}` vào `%APPDATA%/LiteRAW/consent-log.jsonl`, và áp dụng ngay không khởi động lại. Khi **bật**, nhật ký SHALL ghi xong trước khi công tắc có hiệu lực (ghi lỗi ⇒ giữ tắt, trả lỗi IPC); khi **tắt**, công tắc SHALL có hiệu lực trước, lỗi ghi nhật ký chỉ `warn`. `settings_set` SHALL từ chối `/privacy/{crash_reports,telemetry,consent_version,consent_at}` với `E_INVALID_ARG{path}`; `settings_reset("privacy")` SHALL tắt công tắc, giữ `consent_version` và ghi nhật ký rút đồng ý. | Luật 91/2025 (đồng ý rõ ràng, lưu bằng chứng), DEC-144 |
| REQ-D06-05 | Event | WHEN người dùng tắt báo lỗi đã bật, hệ thống SHALL trong ≤ 1 s dừng gửi: không bắt đầu lần thử mới, ngắt kết nối của request đang gửi sau khối dữ liệu đang ghi (≤ 16 KiB), và không gửi tín hiệu phiên nào nữa. | FR-194, Luật 91/2025 (rút đồng ý) |
| REQ-D06-06 | Event | WHEN `POLICY_VERSION` nhúng trong app có major lớn hơn `consent_version` đã lưu, hệ thống SHALL đặt các công tắc về tắt (ghi nhật ký `source = policy_major_reset` nếu đang bật) và hỏi lại theo REQ-D06-03. | DEC-144 |
| REQ-D06-08 | Ubiquitous | Payload gửi đi SHALL không chứa: điểm ảnh, thumbnail, histogram, landmark, mask, embedding, EXIF/GPS, số serial máy ảnh, đường dẫn, tên tệp, tên preset do người dùng tạo, giá trị slider, tên người dùng/máy, email, IP, `lid`, `machine_hash`, salt cài đặt. Mã băm đường dẫn `<h:xxxxxxxx>` của F06 SHALL được thay bằng `<h:0>` trước khi gửi, vì băm 32 bit có thể bị dò ngược. | Constitution 1.3–1.4, NFR-048, NFR-049, 07_SEC §6 |
| REQ-D06-09 | Ubiquitous | Ngay trước khi gửi, hệ thống SHALL chạy `PiiGuard` trên từng giá trị chuỗi của các phần JSON trong envelope: mẫu PII của F06 (`redaction-rules.md` §3, cùng whitelist theo khóa `version`/`driver`/`build`) + giá trị nhạy cảm đang biết lúc chạy (home, username, tên máy, tên 200 tệp mới nhất trong thư viện, `lid`, `machine_hash` nếu có; thành phần ≥ 3 ký tự). IF có trùng THEN hệ thống SHALL không gửi báo cáo đó, ghi `warn` chỉ gồm tên nhóm (không chép giá trị). Một mẫu không biên dịch được SHALL tính là trùng (fail closed). | DEC-147, REQ-F06-03 |
| REQ-D06-12 | Optional | WHERE build không có cấu hình đích của một mục đích (báo lỗi: `LITERAW_SENTRY_DSN` lúc biên dịch; thống kê: luôn vắng ở v1), hệ thống SHALL ẩn công tắc của mục đích đó, hiện chú thích "chưa áp dụng ở phiên bản này", và `priv_set_consent` bật mục đích đó SHALL trả `E_INVALID_ARG`. Không mục đích nào khả dụng ⇒ không hiện hộp thoại REQ-D06-03. Workflow phát hành SHALL chỉ đặt DSN cho kênh beta/prod sau khi Legal ký verification §5. | DEC-147, Q-21 |
| REQ-D06-13 | Event | WHEN người dùng bấm "Gửi báo cáo" cho một báo cáo trong thông báo crash F06 hoặc "Minh bạch dữ liệu" và đồng ý báo lỗi có hiệu lực, hệ thống SHALL gửi nội dung `*-panic.json` hoặc `*.dmp.json` đã che, chỉ gồm trường của `crash-report.schema.json` (F06). Không báo cáo nào được tự gửi. Minidump `.dmp` SHALL chỉ kèm khi người dùng tick "Kèm minidump" cho đúng báo cáo đó sau khi xem cảnh báo, và chỉ gửi **bản sao** đã ghi đè cùng độ dài mọi lần xuất hiện (UTF-8 và UTF-16LE, không phân biệt hoa thường ASCII) của giá trị nhạy cảm ở REQ-D06-09. Gửi xong, báo cáo SHALL được đánh dấu đã xử lý (`CrashLedger::dismiss`) và ghi `{report_id, event_id, at, bytes, minidump}` vào `crash-sent.jsonl` (giữ 90 ngày). | FR-193, REQ-F06-10, Q-F06-03, DEC-148 |
| REQ-D06-14 | Unwanted | IF báo cáo > 5 MB sau nén, hoặc `PiiGuard` chặn, hoặc gửi lỗi 3 lần (chỉ thử lại với lỗi mạng, 429, 5xx) THEN hệ thống SHALL giữ báo cáo cục bộ ở trạng thái chưa xử lý (F06 retention), trả `failed{reason}` với `reason ∈ {too_large, pii_blocked, network}` và UI SHALL đề nghị tạo gói chẩn đoán thay thế. Lỗi gửi SHALL không panic. | FR-193, REQ-F06-17, Constitution 12.1 |
| REQ-D06-15 | Ubiquitous | Hệ thống SHALL không khởi tạo Sentry `Client`/`Hub` và không bật integration nào (panic, backtrace, contexts, breadcrumbs, session tự động); crate `sentry` chỉ dùng cho kiểu envelope. Envelope SHALL không có `user`, `server_name`, `sent_at`, IP; HTTP SHALL chỉ tới host của DSN, chỉ HTTPS (trừ loopback cho test), không theo redirect. | DEC-148, 05_OBS §2 |
| REQ-D06-16 | Optional | WHERE đồng ý báo lỗi có hiệu lực, hệ thống SHALL lúc khởi động gửi một mục Sentry `sessions` tổng hợp cho **phiên liền trước** (nếu phiên đó bắt đầu sau `consent_at`): `exited`, `crashed` (có báo cáo crash trong phiên) hoặc `abnormal` (thoát không sạch, không có báo cáo), kèm `release` và `environment`; không `did`, không `sid`, `started` làm tròn xuống giờ. Gửi lỗi SHALL bỏ qua, không tích lũy. | NFR-031, Q-F06-06 |
| REQ-D06-17 | Event | WHEN người dùng mở "Minh bạch dữ liệu", UI SHALL hiển thị: với mỗi crash report chờ gửi, toàn văn phần JSON của envelope đúng byte sẽ gửi (trước nén), kích thước và việc có minidump; mẫu tín hiệu phiên; danh sách đã gửi (`event_id`, thời điểm, kích thước); trạng thái các công tắc. Xem trước SHALL dùng được cả khi chưa đồng ý. | FR-196, US-113 |
| REQ-D06-18 | Event | WHEN người dùng chọn "Xóa dữ liệu của tôi" và xác nhận, hệ thống SHALL xóa mọi crash report cục bộ (panic JSON, `.dmp`, `.dmp.json`) mà không đổi `ledger.json` và lựa chọn đồng ý, rồi hiển thị danh sách `event_id` đã gửi cùng hướng dẫn liên hệ để yêu cầu xóa phía máy chủ. Gửi yêu cầu xóa tự động theo `telemetry_id` hoãn sau v1. | Luật 91/2025 (quyền xóa), 02_PRIVACY §8 |
| REQ-D06-19 | State | WHILE Air-gapped bật (M02 `privacy.air_gapped`), hệ thống SHALL coi như mọi công tắc tắt cho việc gửi (không đổi lựa chọn đã lưu), lệnh gửi trả `E_NETWORK_OFF`, và hiển thị trạng thái này trong mục Quyền riêng tư. | 07_SEC §2, REQ-M02-09 |
| REQ-D06-20 | Ubiquitous | Mọi văn bản đồng ý/chính sách hiển thị SHALL nằm trong `locales/*.json` (vi chuẩn, en đủ), nêu: mục đích, loại dữ liệu, nơi xử lý/nhà cung cấp (v1: Sentry), có thể chuyển ra nước ngoài, thời hạn lưu (DEC-146: báo lỗi 90 ngày), quyền rút đồng ý/xóa, liên hệ; trích dẫn Luật 91/2025/QH15 + NĐ 356/2025, không trích NĐ 13/2023; bản cuối SHALL có Legal duyệt trước khi build nào có DSN được phát hành. | BLK-011, DEC-026, DEC-146, NFR-050 |

**Hoãn sau v1** (giữ ID để truy vết; không triển khai hay kiểm ở v1, mở lại qua CHG khi Q-21 đóng và có endpoint):

| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D06-07 | Ubiquitous | **Hoãn sau v1.** Mọi sự kiện telemetry SHALL hợp lệ theo danh mục đóng `contracts/telemetry-event.schema.json`: tên sự kiện thuộc enum, mọi thuộc tính là enum, boolean, số nguyên bucket hoặc phiên bản semver; schema SHALL không có trường chuỗi tự do; sự kiện không hợp lệ SHALL bị loại trước khi vào outbox và đếm `rejected`. | DEC-147, NFR-048 |
| REQ-D06-10 | Ubiquitous | **Hoãn sau v1.** `telemetry_id` SHALL là UUIDv4 ngẫu nhiên lưu cục bộ, tự xoay sau 90 ngày, đặt lại bằng nút "Đặt lại ID"; SHALL không suy ra từ và không gửi cùng license, `machine_hash`, salt cài đặt. (Crash report không mang ID người dùng: áp dụng ngay ở v1 qua REQ-D06-15, -16.) | DEC-145, 05_OBS §4 |
| REQ-D06-11 | State | **Hoãn sau v1.** WHILE `privacy.telemetry=true` và không Air-gapped, hệ thống SHALL gom sự kiện vào outbox (≤ 200 sự kiện, bỏ cũ nhất khi đầy) và gửi theo lô ≤ 1 lần/giờ qua `literaw-app::net` tới `https://t.<domain>/v1/batch` (gzip, timeout 10 s, không retry quá 3 lần/lô); lỗi mạng SHALL không hiện hộp thoại lỗi. | 05_OBS §4, 07_SEC §2 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D06-01** (REQ-D06-01, -02) — Given cài mới với từng cấu hình dev/beta/prod và biến môi trường bất kỳ, When khởi động và dùng luồng vàng, Then `priv_get_consent()` trả `telemetry:false, crash:false`, không tệp outbox, proxy ghi 0 kết nối; mã nguồn không có giá trị mặc định `true` cho 2 cờ; Given `settings.json` sửa tay `crash_reports:true` mà `consent_version:null`, Then đồng ý vẫn không có hiệu lực.
  - Kiểm chứng: TC-UNIT-TEL-001, TC-INT-TEL-001
- **AC-D06-02** (REQ-D06-03, -04, -06) — Given lần đầu và build có DSN giả, When đóng wizard (hoàn tất hoặc bỏ qua), Then hộp thoại hiện 1 lần, công tắc tắt, Enter và Esc = "Để sau" giữ tắt, khởi động lại không hiện nữa; bật báo lỗi → `consent-log.jsonl` có 1 bản ghi đúng schema `contracts/consent-record.schema.json`; nhật ký không ghi được → công tắc vẫn tắt; `settings_set{privacy:{crash_reports:true}}` → `E_INVALID_ARG`; `settings_reset("privacy")` → tắt + 1 bản ghi rút; nâng `POLICY_VERSION` major → tắt, hộp thoại hiện lại.
  - Kiểm chứng: TC-E2E-TEL-001, TC-UNIT-TEL-002
- **AC-D06-03** (REQ-D06-05) — Given báo lỗi bật và đang gửi báo cáo kèm minidump tới mock đọc chậm, When tắt báo lỗi, Then ≤ 1 s kết nối bị ngắt, mock không nhận đủ body, không request mới; Given đang chờ giữa hai lần thử, Then không có lần thử tiếp theo.
  - Kiểm chứng: TC-INT-TEL-002
- **AC-D06-05** (REQ-D06-08, -09) — Given báo cáo có chèn cố ý `C:\Users\Hạnh\…`, tên tệp trong thư viện, `lid` license test, When chuẩn bị gửi, Then bị chặn `pii_blocked`, log `warn` không chứa giá trị trùng, mock nhận 0 request; Given báo cáo sạch có `gpu_driver = 32.0.15.6636`, Then gửi được; Given proptest 10 000 báo cáo sinh từ corpus PII đi qua bộ che F06, Then payload không còn chuỗi đầu vào ≥ 3 ký tự và không còn mã băm khác `<h:0>`.
  - Kiểm chứng: TC-UNIT-TEL-005
- **AC-D06-07** (REQ-D06-12, -19) — Given build không có DSN, Then công tắc báo lỗi ẩn, có chú thích, không hộp thoại, `priv_set_consent{crash:true}` → `E_INVALID_ARG`; mọi build v1: công tắc thống kê ẩn; Given Air-gapped và báo lỗi bật, When gửi, Then `E_NETWORK_OFF`, 0 kết nối, không tín hiệu phiên, mục Quyền riêng tư hiển thị "đang tắt do chế độ ngoại tuyến".
  - Kiểm chứng: TC-INT-TEL-003
- **AC-D06-08** (REQ-D06-13, -14, -15) — Given báo lỗi bật, 1 panic report + 1 minidump, When khởi động mà không bấm gửi, Then 0 crash request; When bấm gửi không tick minidump, Then mock nhận 1 envelope chỉ có event JSON (không attachment), không `user`, `server_name`, IP, ID người dùng; tick minidump cho báo cáo thứ hai → có attachment, không còn username/home ở UTF-8 và UTF-16LE, tệp gốc không đổi; envelope > 5 MB sau nén → `failed{too_large}`; mock 503 → 3 lần thử rồi `failed{network}`, báo cáo vẫn chờ; redirect → không theo.
  - Kiểm chứng: TC-INT-TEL-004
- **AC-D06-09** (REQ-D06-16) — Given báo lỗi bật, When 4 lần khởi động với 3 phiên trước lần lượt sạch, crash, mất điện, Then mock nhận 3 mục `sessions` lần lượt `exited`, `crashed`, `abnormal`, không `did`/`sid`; phiên bắt đầu trước `consent_at` → không gửi; báo lỗi tắt → 0.
  - Kiểm chứng: TC-INT-TEL-005
- **AC-D06-10** (REQ-D06-17) — Given 1 crash report chờ gửi, When mở "Minh bạch dữ liệu" rồi gửi, Then phần JSON hiển thị trùng byte (so hash) với phần JSON mock nhận sau giải nén; lần gửi xuất hiện trong danh sách đã gửi.
  - Kiểm chứng: TC-INT-TEL-006, TC-E2E-TEL-002
- **AC-D06-11** (REQ-D06-18) — Given 2 crash report cục bộ và 1 lần đã gửi, When "Xóa dữ liệu của tôi" và xác nhận, Then thư mục `crash/` chỉ còn `ledger.json` và `crash-sent.jsonl`, lựa chọn đồng ý giữ nguyên, hướng dẫn hiển thị `event_id` đã gửi, 0 kết nối.
  - Kiểm chứng: TC-INT-TEL-007
- **AC-D06-12** (REQ-D06-20) — Given `locales/vi.json`/`en.json`, When chạy kiểm nội dung, Then mọi key `common.privacy.*` tồn tại cả 2 ngôn ngữ, không key nào chứa "13/2023", có chuỗi "91/2025/QH15" trong chú thích pháp lý; checklist Legal ký trong verification.
  - Kiểm chứng: TC-UNIT-TEL-007

**Hoãn sau v1** (đi cùng REQ hoãn, không chặn nghiệm thu v1):
- **AC-D06-04** (REQ-D06-07, -11; **hoãn sau v1**) — Given generator proptest sinh 10 000 sự kiện từ mọi hàm `track_*` với đầu vào chứa chuỗi PII, When tuần tự hóa, Then mọi sự kiện hợp lệ schema và không chứa chuỗi đầu vào nào; schema không có `"type":"string"` thiếu `enum`/`pattern`; Given 500 sự kiện trong 3 giờ (clock giả), Then ≤ 3 lô, mỗi lô ≤ 200 sự kiện, gzip, mất mạng không có dialog.
  - Kiểm chứng: TC-UNIT-TEL-003, TC-UNIT-TEL-004, TC-INT-TEL-008
- **AC-D06-06** (REQ-D06-10; **hoãn sau v1**) — Given clock giả, When qua 90 ngày hoặc bấm "Đặt lại ID", Then `telemetry_id` mới (UUIDv4 hợp lệ), khác cũ; ID không xuất hiện trong crash payload, license request hay `settings.redacted.json`.
  - Kiểm chứng: TC-UNIT-TEL-006

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Kết nối khi tắt | 0 | proxy | TC-INT-TEL-001 |
| RAM thêm khi tắt | 0 (không khởi tạo client) | kiểm `OnceLock` rỗng trong test | TC-INT-TEL-001 |
| Crash report gửi | ≤ 5 MB/báo cáo sau nén (FR-193) | mock | TC-INT-TEL-004 |
| Dừng gửi khi rút đồng ý | ≤ 1 s | mock đọc chậm | TC-INT-TEL-002 |
| Tác động khởi động của tín hiệu phiên | Không chặn UI; luồng nền, ≤ 1 request | integration | TC-INT-TEL-005 |
| `track_*` bật ≤ 2 µs p99, tắt ≤ 20 ns; băng thông ≤ 20 KB/giờ (hoãn sau v1) | — | criterion, mock | TC-PERF-TEL-001 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới: `common.privacy.{dialog_title,dialog_body,send_list,never_send_list,later,save,policy_link,legal_basis,transfer_notice,retention,telemetry_unavailable,crash_unavailable,air_gapped_note,transparency_title,pending_empty,session_sample,sent_list,sent_empty,delete_confirm,delete_done,contact,minidump_warning,enable_crash_link,sent,failed_too_large,failed_pii,failed_network}`; `common.settings.section.privacy`; tool-leaf đủ 4 trường: `common.settings.privacy.{crash_reports,view_data,delete_data}`. Dùng lại `common.crash.send`, `common.diagnostics.minidump_toggle`, `common.error.{consent_required,network_off}`.
- Hoãn sau v1: tool-leaf `common.settings.privacy.{telemetry,reset_id}` và key danh mục sự kiện (phải ≤ 4 đoạn theo `locale.schema.json`).
- Mục sổ hướng dẫn mới trong `12-cau-hoi-thuong-gap`: `#quyen-rieng-tu`, `#du-lieu-gui-di`, `#xoa-du-lieu` (vi + en cùng anchor, DEC-102).
- Văn phong: ngôn ngữ đời thường, câu đầu luôn "Ảnh của bạn không bao giờ rời máy"; không dark pattern (không nút "Đồng ý" nổi bật hơn "Để sau", không tick sẵn, không hỏi lại khi người dùng đã từ chối trừ REQ-D06-06).
- Thông báo crash F06: đồng ý tắt và DSN có → thêm liên kết "Bật gửi báo cáo lỗi…" mở mục Quyền riêng tư; không hỏi đồng ý ngay trong thông báo crash.
- A11y: công tắc có nhãn và `aria-describedby` tới mô tả dữ liệu; hộp thoại focus trap, Esc = "Để sau"; JSON xem trước dùng vùng cuộn có thể đọc bằng trình đọc màn hình.

## 7. Dữ liệu & hợp đồng
- `contracts/consent-record.schema.json` — bản ghi đồng ý cục bộ + khối `privacy` trong settings.
- `contracts/privacy_types.rs` — API Rust v1: `ConsentStore`, `PiiGuard`, `CrashEnvelope`, `CrashSender`; phần thống kê ghi rõ hoãn.
- `contracts/no-pii-test-plan.md` — đặc tả bộ test "không PII trong payload".
- `contracts/telemetry-event.schema.json` — danh mục sự kiện đóng (DEC-147), **hoãn sau v1**, chưa sinh từ mã.
- IPC (F04; cộng thêm, tăng minor `apiVersion`): `priv_get_consent` → `{telemetry, crash, telemetryAvailable, crashAvailable, airGapped, needsPrompt, consentVersion}`; `priv_set_consent{telemetry, crash, source}` → `{consentVersion}`; `priv_preview_outbox` → `{session, sent[]}`; `priv_crash_preview{id}` → `{json, bytes, hasMinidump}`; `priv_crash_send{id, includeMinidump}` → `{status: "sent", eventId} | {status: "failed", reason}`; `priv_delete_my_data` → `{eventIds[]}`. Lỗi dùng mã có sẵn: `E_CONSENT_REQUIRED`, `E_NETWORK_OFF`, `E_NOT_FOUND`, `E_INVALID_ARG`, `E_PERMISSION`. Không event mới: đổi đồng ý phát `settings://changed{paths}` có sẵn.
- Settings (khối `privacy`, `x-owner = SPEC-D06`): thêm trường có kiểu `telemetry: bool`, `crash_reports: bool`, `consent_version: string|null`, `consent_at: string|null` cạnh `air_gapped`; `schema_version` giữ 2 (cộng thêm, có mặc định). CHG-0110 là CHG cho phép sinh lại `SPEC-U09/contracts/settings.schema.json` với bốn trường này.
- Tệp: `%APPDATA%/LiteRAW/consent-log.jsonl`; `crash-sent.jsonl` trong thư mục `crash/` của F06. Gói chẩn đoán F06 không chứa hai tệp này.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc đã merge: SPEC-F06 (artefact crash, `Redactor`, `CrashLedger`, `app://crash-pending`, `CrashNotice.onSend`), SPEC-F04, SPEC-F05, SPEC-U07 (`onboarding_finished`), SPEC-U09 (registry, `SettingsStore`), SPEC-M02 (`privacy.air_gapped`, mẫu `net::HttpModelFetcher`). Chưa có: SPEC-D05 (DSN; chỉ cần cho staging và phát hành, mã kiểm được bằng mock), SPEC-D04 (`lid`, `machine_hash`).
- Khoảng trống của mã đã merge mà T-D06-13 phải đóng: `main.rs` chưa gọi `install_panic_hook` nên app thật chưa tạo `*-panic.json` (REQ-F06-07).
- Rủi ro pháp lý: chuyển dữ liệu ra nước ngoài (Sentry US/EU), hồ sơ đánh giá tác động, nghĩa vụ lưu trữ tại VN (Luật 116/2025) → **Q-21**. Chưa có xác nhận của Legal thì không build nào có DSN được phát hành, v1 vẫn phát hành được với báo lỗi ẩn.
- Rủi ro dữ liệu: thông điệp panic và 50 dòng log là văn bản tự do; che + `PiiGuard` không bắt được mọi tên riêng → người dùng xem đúng nội dung và tự bấm gửi. Minidump còn có thể chứa dữ liệu lạ trong stack sau khi che → tick riêng từng báo cáo, có cảnh báo.
- Rủi ro mẫu lệch: chỉ người opt-in và gửi lỗi bị bỏ → NFR-031 đo trên mẫu nhỏ (Q-F06-06); không có DSN thì NFR-031 không đo được.

## 9. Câu hỏi mở (phải rỗng trước Approved)
> Đóng theo ủy quyền của chủ dự án (`CHG-0110`). Việc đóng câu hỏi ở đây **không** thay xác nhận của Legal: phần pháp lý của Q-21 vẫn mở trong `01_CONCEPT_CLARITY.md` và được khóa bằng cổng DSN (REQ-D06-12).

- [x] Q-D06-01 — Vị trí xử lý, hồ sơ chuyển dữ liệu ra nước ngoài, DPIA (Q-21). — Legal → **Chốt (CHG-0110):** theo mặc định của Q-21: v1 chỉ báo lỗi qua Sentry, thống kê hoãn sau v1. Vùng Sentry là cấu hình DSN, không nằm trong mã. DSN beta/prod chỉ đặt sau khi Legal ký verification §5; trước đó công tắc ẩn.
- [x] Q-D06-02 — Thời hạn lưu 90 ngày hay 13 tháng. — Legal → **Chốt (CHG-0110):** theo DEC-146; v1 chỉ có báo lỗi 90 ngày. Số này vào văn bản Legal duyệt (REQ-D06-20).
- [x] Q-D06-03 — Crate `sentry` và HTTP client. — Tech Lead → **Chốt (CHG-0110):** `sentry` (MIT) `default-features=false`, không bật feature transport nào, chỉ lấy kiểu envelope; byte gửi bằng `reqwest` + rustls đã có trong `literaw-app::net`. Lý do: một HTTP client, `PiiGuard` và xem trước chạy trên đúng byte gửi, ngắt được khi rút đồng ý. Crate đã có trong BOM (`01_OSS_CATALOG.md` dòng 19); `cargo deny check` ở T-D06-07.
- [x] Q-D06-04 — Hỏi lúc crash đầu tiên hay lần chạy đầu. — UX + PM → **Chốt (CHG-0110):** DEC-144: hỏi 1 lần sau wizard; thông báo crash chỉ có liên kết tới mục Quyền riêng tư.
- [x] Q-D06-05 — `raw_make` trong context crash và sự kiện `raw_open`. — Legal → **Chốt (CHG-0110):** không gửi ở v1 (`crash-report.schema.json` của F06 không có trường này, và bỏ đi thì không cần Legal xác nhận); `raw_open` hoãn cùng danh mục sự kiện.
- [x] Q-D06-06 — NFR-050, 05_OBS §7, 04_INFRA §7 dẫn NĐ 13/2023. — BA → **Chốt (CHG-0110):** ba chỗ này đã dẫn Luật 91/2025/QH15 + NĐ 356/2025; chỉ còn `11-legal/02_PRIVACY_POLICY_DRAFT.md` dẫn bản cũ, Legal sửa theo BLK-011.
