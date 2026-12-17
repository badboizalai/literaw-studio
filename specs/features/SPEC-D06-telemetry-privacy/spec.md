---
id: SPEC-D06
title: Telemetry & báo cáo crash opt-in, đồng ý, minh bạch dữ liệu, tuân thủ quyền riêng tư
status: Draft
version: 0.1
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

> Hiến chương Điều 1.2 (telemetry/crash **opt-in, mặc định tắt**, nội dung minh bạch, không gửi ảnh/metadata ảnh/đường dẫn), 1.3, 1.4; CLAUDE.md quy tắc 7 ("không gửi dữ liệu ảnh ra mạng; không thêm telemetry mặc định bật"). Pháp lý: **Luật Bảo vệ dữ liệu cá nhân 91/2025/QH15** (hiệu lực 01/01/2026) + **NĐ 356/2025/NĐ-CP** thay NĐ 13/2023 (BLK-011, DEC-026, STD-D01/D02); Luật An ninh mạng 116/2025/QH15 (STD-D03, chờ nghị định). Nguồn: `04-architecture/07_SECURITY_PRIVACY_ARCH.md` §6, `09-devops/05_OBSERVABILITY.md`, `11-legal/02_PRIVACY_POLICY_DRAFT.md`, SPEC-F06 (log/crash cục bộ, bộ che PII). Quyết định: DEC-144..DEC-148 (chốt khi viết spec này).

## 1. Bối cảnh & mục tiêu
SPEC-F06 tạo log, panic report, minidump và gói chẩn đoán **cục bộ**, đã che PII, và cam kết 0 kết nối khi chưa đồng ý (REQ-F06-12). Spec này thêm phần **gửi có đồng ý**: (1) màn hình đồng ý tách 2 mục đích (báo lỗi, thống kê sử dụng), mặc định **không**; (2) gửi crash report (panic JSON đã che, minidump chỉ khi người dùng tick riêng) lên Sentry; (3) telemetry sử dụng ẩn danh theo **danh mục sự kiện đóng** (schema cấm chuỗi tự do — DEC-147); (4) trang "Minh bạch dữ liệu" hiển thị đúng byte sẽ gửi (FR-196); (5) rút đồng ý, đặt lại ID, yêu cầu xóa dữ liệu. Mục tiêu: đo crash-free (NFR-031) và mức dùng tính năng cho người opt-in, **không bao giờ** gửi ảnh, khuôn mặt, đường dẫn, tên tệp, EXIF hay định danh liên kết được với người mua.

## 2. Phạm vi
- Trong phạm vi:
  - Hộp thoại đồng ý lần đầu (sau wizard U07, không phải bước wizard — DEC-144); Cài đặt → Quyền riêng tư; lưu `privacy.*` + nhật ký đồng ý cục bộ.
  - Danh mục sự kiện đóng v1 (`contracts/telemetry-event.schema.json`), validator tại thời điểm ghi outbox, outbox `telemetry-outbox.jsonl`, gom gửi ≤ 1 lần/giờ.
  - `telemetry_id` UUIDv4 xoay vòng 90 ngày, đặt lại được, tách biệt license/`machine_hash`/`install_id_salt` (DEC-145).
  - Gửi crash: đọc artefact F06, che lần 3 + PII scan trước khi gửi, envelope Sentry qua crate `sentry` chỉ làm transport (DEC-148).
  - Trang "Minh bạch dữ liệu" (FR-196), "Xóa dữ liệu của tôi", liên kết chính sách riêng tư vi/en (văn bản do Legal duyệt).
  - Test "không PII trong payload" (unit/property + integration proxy).
- **Ngoài phạm vi (Out of scope):**
  - Log/crash/gói chẩn đoán cục bộ, bộ che `Redactor` (SPEC-F06 — tái sử dụng).
  - Hạ tầng Sentry/PostHog/proxy `t.<domain>` (SPEC-D05; telemetry backend bật chỉ khi Q-21 xong).
  - Update check (SPEC-D03 — mặc định bật theo 07_SEC §6, không chứa ID), kích hoạt license (SPEC-D04).
  - Upload symbol PDB (release pipeline D02/D03), dashboard/alert (D05).
  - Nội dung pháp lý chính sách riêng tư (Legal sở hữu `11-legal/02`); spec chỉ định chỗ hiển thị + key.
  - Bất kỳ dữ liệu khuôn mặt (landmark, mask, embedding) — cấm tuyệt đối (07_SEC §6, NFR-049), không có tùy chọn.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D06-01 | Ubiquitous | Cài đặt mặc định SHALL là `privacy.telemetry=false`, `privacy.crash_reports=false`, `privacy.consent_version=null`; build nào (dev/beta/prod) cũng SHALL không có cờ, biến môi trường hay cấu hình nhúng làm thay đổi mặc định này. | Constitution 1.2, CLAUDE.md quy tắc 7, NFR-047 |
| REQ-D06-02 | State | WHILE `privacy.telemetry=false` và `privacy.crash_reports=false`, hệ thống SHALL không tạo outbox, không khởi tạo client Sentry/HTTP telemetry và không mở kết nối nào tới host báo lỗi/telemetry. | REQ-F06-12, NFR-047 |
| REQ-D06-03 | Event | WHEN wizard U07 đóng lần đầu (hoàn tất hoặc bỏ qua) và `consent_version=null`, hệ thống SHALL hiển thị hộp thoại "Quyền riêng tư" với 2 công tắc riêng (báo lỗi; thống kê sử dụng) **đều tắt**, tóm tắt dữ liệu gửi/không gửi, liên kết chính sách; nút mặc định "Để sau" giữ cả hai tắt; hộp thoại SHALL không chặn việc dùng app và chỉ hiện 1 lần. | DEC-144, 05_OBS §7, FR-194 |
| REQ-D06-04 | Event | WHEN người dùng bật/tắt một công tắc (hộp thoại hoặc Cài đặt), hệ thống SHALL lưu `privacy.*` nguyên tử, ghi bản ghi đồng ý cục bộ `{purpose, granted, policy_version, at, ui_locale}` vào `%APPDATA%/LiteRAW/consent-log.jsonl`, và áp dụng ngay không khởi động lại. | Luật 91/2025 (đồng ý rõ ràng, lưu bằng chứng), DEC-144 |
| REQ-D06-05 | Event | WHEN người dùng tắt một mục đích đã bật, hệ thống SHALL trong ≤ 1 s dừng gửi cho mục đích đó, xóa phần outbox tương ứng chưa gửi, và không gửi thêm byte nào kể cả lô đang chờ. | FR-194, Luật 91/2025 (rút đồng ý) |
| REQ-D06-06 | Event | WHEN `policy_version` nhúng trong app có major lớn hơn `consent_version` đã lưu, hệ thống SHALL đặt cả hai công tắc về tắt và hỏi lại theo REQ-D06-03. | DEC-144 |
| REQ-D06-07 | Ubiquitous | Mọi sự kiện telemetry SHALL hợp lệ theo danh mục đóng `contracts/telemetry-event.schema.json`: tên sự kiện thuộc enum, mọi thuộc tính là enum, boolean, số nguyên bucket hoặc phiên bản semver; schema SHALL không có trường chuỗi tự do; sự kiện không hợp lệ SHALL bị loại trước khi vào outbox và đếm `rejected`. | DEC-147, NFR-048 |
| REQ-D06-08 | Ubiquitous | Payload gửi đi (telemetry và crash) SHALL không chứa: điểm ảnh, thumbnail, histogram, landmark, mask, embedding, EXIF/GPS, tên/số serial máy ảnh, đường dẫn, tên tệp, tên preset do người dùng tạo, giá trị slider, tên người dùng/máy, email, IP, `lid`, `machine_hash`, `install_id_salt`. | Constitution 1.3–1.4, NFR-048, NFR-049, 07_SEC §6 |
| REQ-D06-09 | Ubiquitous | Ngay trước khi gửi, hệ thống SHALL chạy `PiiGuard` trên byte đã tuần tự hóa: mẫu PII của F06 (`redaction-rules.md` §3) + danh sách giá trị nhạy cảm đang biết lúc chạy (home, username, tên máy, tên 200 tệp mở gần nhất, `lid`, `machine_hash`); IF có trùng THEN hệ thống SHALL hủy cả lô, ghi `warn` (không chép giá trị trùng) và không gửi. | DEC-147, REQ-F06-03 |
| REQ-D06-10 | Ubiquitous | `telemetry_id` SHALL là UUIDv4 ngẫu nhiên lưu cục bộ, tự xoay sau 90 ngày, đặt lại bằng nút "Đặt lại ID"; SHALL không suy ra từ và không gửi cùng license, `machine_hash`, `install_id_salt`; crash report SHALL không mang ID người dùng. | DEC-145, 05_OBS §4 |
| REQ-D06-11 | State | WHILE `privacy.telemetry=true` và không Air-gapped, hệ thống SHALL gom sự kiện vào outbox (≤ 200 sự kiện, bỏ cũ nhất khi đầy) và gửi theo lô ≤ 1 lần/giờ qua `literaw-app::net` tới `https://t.<domain>/v1/batch` (gzip, timeout 10 s, không retry quá 3 lần/lô); lỗi mạng SHALL không hiện hộp thoại lỗi. | 05_OBS §4, 07_SEC §2 |
| REQ-D06-12 | Optional | WHERE cấu hình build không có endpoint telemetry (mặc định tới khi Q-21 đóng), hệ thống SHALL ẩn công tắc "thống kê sử dụng" (hiện chú thích "chưa áp dụng ở phiên bản này") và chỉ cung cấp báo lỗi. | DEC-147, Q-21 |
| REQ-D06-13 | Event | WHEN có crash report chưa xử lý (event `app://crash-pending` của F06) và `privacy.crash_reports=true`, hệ thống SHALL gửi `*-panic.json` (đã che) kèm context tối thiểu (version, build, OS build, GPU vendor/driver, backend, locale, `raw_make` nếu có) lên Sentry; minidump `.dmp` SHALL chỉ được gửi khi người dùng tick "Kèm minidump" cho đúng báo cáo đó sau khi xem cảnh báo. | FR-193, REQ-F06-10, DEC-148 |
| REQ-D06-14 | Unwanted | IF báo cáo crash > 5 MB sau nén, hoặc PII scan thất bại, hoặc gửi lỗi 3 lần THEN hệ thống SHALL giữ báo cáo cục bộ (F06 retention), đánh dấu `send_failed{reason}` và cho phép người dùng tạo gói chẩn đoán thay thế. | FR-193, REQ-F06-17 |
| REQ-D06-15 | Ubiquitous | Client Sentry SHALL khởi tạo với `send_default_pii=false`, không integration tự động (panic, backtrace hook, breadcrumbs HTTP/console, session tracking ngoài phạm vi REQ-D06-16), `before_send` gọi `PiiGuard`, `server_name` rỗng, không `user`. | DEC-148, 05_OBS §2 |
| REQ-D06-16 | Optional | WHERE `privacy.crash_reports=true`, hệ thống SHALL gửi tín hiệu phiên tối thiểu (bắt đầu/kết thúc sạch/crash, version, không ID) để đo crash-free sessions (NFR-031), gộp vào cùng lô gửi, không gửi khi tắt. | NFR-031, Q-F06-06 |
| REQ-D06-17 | Event | WHEN người dùng mở "Minh bạch dữ liệu", UI SHALL hiển thị: danh mục sự kiện (tên + thuộc tính + mục đích, vi/en), ≤ 200 sự kiện trong outbox dạng JSON đúng byte sẽ gửi, thời điểm và kích thước lô gửi gần nhất, crash report chờ gửi kèm nội dung xem trước, trạng thái 2 công tắc. | FR-196, US-113 |
| REQ-D06-18 | Event | WHEN người dùng chọn "Xóa dữ liệu của tôi", hệ thống SHALL (nếu có mạng) gửi yêu cầu xóa kèm `telemetry_id` hiện tại tới `t.<domain>/v1/delete`, rồi luôn xóa outbox, đặt lại `telemetry_id`, xóa crash report chờ gửi, và hiển thị hướng dẫn liên hệ cho dữ liệu đã gửi trước lần xoay ID. | Luật 91/2025 (quyền xóa), 02_PRIVACY §8 |
| REQ-D06-19 | State | WHILE Air-gapped bật (M02 `privacy.air_gapped`), hệ thống SHALL coi như cả hai công tắc tắt cho việc gửi (không đổi lựa chọn đã lưu) và hiển thị trạng thái này trong Cài đặt. | 07_SEC §2, REQ-M02-09 |
| REQ-D06-20 | Ubiquitous | Mọi văn bản đồng ý/chính sách hiển thị SHALL nằm trong `locales/*.json` (vi chuẩn, en đủ), nêu: mục đích, loại dữ liệu, nơi xử lý/nhà cung cấp (Sentry, Cloudflare, telemetry backend), có thể chuyển ra nước ngoài, thời hạn lưu (DEC-146), quyền rút đồng ý/xóa, liên hệ; trích dẫn Luật 91/2025/QH15 + NĐ 356/2025, không trích NĐ 13/2023; bản cuối SHALL có Legal duyệt trước Beta. | BLK-011, DEC-026, DEC-146, NFR-050 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D06-01** (REQ-D06-01, -02) — Given cài mới với từng cấu hình dev/beta/prod và biến môi trường bất kỳ, When khởi động và dùng luồng vàng 10 phút, Then `priv_get_consent()` = `{telemetry:false, crash:false}`, không tệp outbox, proxy ghi 0 kết nối tới host Sentry/telemetry; mã nguồn không có giá trị mặc định `true` cho 2 cờ (test grep + test settings default).
  - Kiểm chứng: TC-UNIT-TEL-001, TC-INT-TEL-001
- **AC-D06-02** (REQ-D06-03, -04, -06) — Given lần đầu, When đóng wizard (hoàn tất hoặc bỏ qua), Then hộp thoại hiện 1 lần, 2 công tắc tắt, Enter = "Để sau" giữ tắt; bật báo lỗi → `consent-log.jsonl` có 1 bản ghi đúng schema `contracts/consent-record.schema.json`; nâng `policy_version` major → cả hai về tắt, hộp thoại hiện lại.
  - Kiểm chứng: TC-E2E-TEL-001, TC-UNIT-TEL-002
- **AC-D06-03** (REQ-D06-05) — Given telemetry bật, outbox 50 sự kiện, đang gửi lô (mock chậm 5 s), When tắt telemetry, Then ≤ 1 s outbox rỗng, request đang chờ bị hủy trước khi body gửi đi (mock ghi 0 byte body), không request mới.
  - Kiểm chứng: TC-INT-TEL-002
- **AC-D06-04** (REQ-D06-07, -08) — Given generator proptest sinh 10 000 sự kiện từ mọi hàm `track_*` với đầu vào chứa chuỗi PII (đường dẫn tiếng Việt, email, tên máy ảnh, serial, tên preset người dùng), When tuần tự hóa, Then mọi sự kiện hợp lệ schema và **không** chứa chuỗi đầu vào nào (chỉ enum/bucket); schema không có `"type":"string"` thiếu `enum`/`pattern` semver (kiểm tĩnh); sự kiện viết tay vi phạm bị `rejected`.
  - Kiểm chứng: TC-UNIT-TEL-003, TC-UNIT-TEL-004
- **AC-D06-05** (REQ-D06-09) — Given lô có chèn cố ý `C:\Users\Hạnh\…`, tên tệp mở gần đây, `lid` license test, When chuẩn bị gửi, Then lô bị hủy, log `warn` không chứa giá trị trùng, mock nhận 0 request; Given lô sạch, Then gửi.
  - Kiểm chứng: TC-UNIT-TEL-005
- **AC-D06-06** (REQ-D06-10) — Given clock giả, When qua 90 ngày hoặc bấm "Đặt lại ID", Then `telemetry_id` mới (UUIDv4 hợp lệ), khác cũ; ID không xuất hiện trong crash payload, license request hay `settings.redacted.json`; không phải hàm của `machine_hash`/`lid` (kiểm trên 1 000 cài giả lập: 0 trùng).
  - Kiểm chứng: TC-UNIT-TEL-006
- **AC-D06-07** (REQ-D06-11, -12, -19) — Given telemetry bật + mock `t.` server, When tạo 500 sự kiện trong 3 giờ (clock giả), Then ≤ 3 lô, mỗi lô ≤ 200 sự kiện, gzip, mất mạng không có dialog; Given build không có endpoint, Then công tắc thống kê ẩn; Given Air-gapped, Then 0 request và Cài đặt hiển thị "đang tắt do chế độ ngoại tuyến".
  - Kiểm chứng: TC-INT-TEL-003
- **AC-D06-08** (REQ-D06-13, -14, -15) — Given crash_reports bật, 1 panic report + 1 minidump, When khởi động và không tick minidump, Then mock Sentry nhận 1 envelope chỉ có event JSON (không attachment `.dmp`), `user` vắng, không `server_name`, IP không có trong body; tick minidump cho báo cáo thứ hai → có attachment; báo cáo 6 MB → không gửi, `send_failed{too_large}`.
  - Kiểm chứng: TC-INT-TEL-004
- **AC-D06-09** (REQ-D06-16) — Given crash_reports bật, When 3 phiên (1 crash, 2 sạch), Then mock nhận 3 tín hiệu phiên không ID; crash_reports tắt → 0.
  - Kiểm chứng: TC-INT-TEL-005
- **AC-D06-10** (REQ-D06-17) — Given outbox 20 sự kiện, When mở "Minh bạch dữ liệu", Then JSON hiển thị trùng byte (so hash) với body lô kế tiếp mock nhận; danh mục hiển thị đủ sự kiện v1 bằng vi và en.
  - Kiểm chứng: TC-INT-TEL-006, TC-E2E-TEL-002
- **AC-D06-11** (REQ-D06-18) — Given có mạng/không mạng, When "Xóa dữ liệu của tôi", Then (có mạng) mock nhận `DELETE`-request với ID cũ; cả hai trường hợp outbox rỗng, ID mới, crash chờ gửi bị xóa, thông báo hướng dẫn hiển thị.
  - Kiểm chứng: TC-INT-TEL-007
- **AC-D06-12** (REQ-D06-20) — Given `locales/vi.json`/`en.json`, When chạy kiểm nội dung, Then mọi key `common.privacy.*` tồn tại cả 2 ngôn ngữ, không key nào chứa "13/2023", có chuỗi "91/2025/QH15" trong chú thích pháp lý; checklist Legal ký trong verification.
  - Kiểm chứng: TC-UNIT-TEL-007

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| `track_*` trên luồng gọi (telemetry bật) | ≤ 2 µs p99; tắt: ≤ 20 ns (nhánh sớm) | criterion | TC-PERF-TEL-001 |
| RAM thêm khi bật | ≤ 2 MB (outbox ≤ 200 sự kiện); tắt: 0 (không khởi tạo) | `bench/idle_ram` | TC-PERF-TEL-001 |
| Băng thông telemetry | ≤ 20 KB/giờ nén | mock đếm | TC-INT-TEL-003 |
| Crash report gửi | ≤ 5 MB/báo cáo (FR-193) | mock | TC-INT-TEL-004 |
| Kết nối khi tắt | 0 | proxy | TC-INT-TEL-001 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới: `common.privacy.{dialog_title,dialog_body,send_list,never_send_list,later,save,policy_link,legal_basis,transfer_notice,retention,crash_label,telemetry_label,telemetry_unavailable,air_gapped_note,transparency_title,outbox_empty,last_batch,delete_done,delete_offline_note,id_reset_done,minidump_warning}`; tool-leaf đủ 4 trường: `common.settings.privacy.{crash_reports,telemetry,view_data,reset_id,delete_data}`; danh mục sự kiện: `common.privacy.event.<event_name>.{title,purpose}`.
- Mục sổ hướng dẫn: `12-cau-hoi-thuong-gap#quyen-rieng-tu`, `#du-lieu-gui-di`, `#xoa-du-lieu` (vi + en cùng anchor, DEC-102).
- Văn phong: ngôn ngữ đời thường, câu đầu luôn "Ảnh của bạn không bao giờ rời máy"; không dark pattern (không nút "Đồng ý" nổi bật hơn "Để sau", không tick sẵn, không hỏi lại khi người dùng đã từ chối trừ REQ-D06-06).
- A11y: công tắc có nhãn và `aria-describedby` tới mô tả dữ liệu; hộp thoại focus trap, Esc = "Để sau"; JSON xem trước dùng vùng cuộn có thể đọc bằng trình đọc màn hình.

## 7. Dữ liệu & hợp đồng
- `contracts/telemetry-event.schema.json` — danh mục sự kiện đóng v1 (DEC-147).
- `contracts/consent-record.schema.json` — bản ghi đồng ý cục bộ + khối `privacy` trong settings.
- `contracts/privacy_types.rs` — API Rust: `ConsentStore`, `Telemetry` (`track_*`), `Outbox`, `PiiGuard`, `CrashUploader`, `TelemetryId`.
- `contracts/no-pii-test-plan.md` — đặc tả bộ test "không PII trong payload".
- IPC (F04; khớp 05_API_CONTRACTS §12 + bổ sung): `priv_get_consent`, `priv_set_consent{telemetry, crash}` → `{consentVersion}`, `priv_preview_outbox` → `{events[], lastBatch?}`, `priv_get_catalog`, `priv_reset_id`, `priv_delete_my_data`, `priv_crash_send{id, includeMinidump}`; event `app://privacy-changed`.
- Settings (06_DATA_MODEL §7): `privacy.{telemetry, crash_reports, consent_version, consent_at}` (đã có 3 trường đầu), `privacy.telemetry_id`, `privacy.telemetry_id_created`; tệp `consent-log.jsonl`, `telemetry-outbox.jsonl` trong `%APPDATA%/LiteRAW/`. Gói chẩn đoán F06 loại `telemetry_id`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F06 (artefact crash, `Redactor`, mẫu PII scan, event `app://crash-pending`), SPEC-F04, SPEC-F05, SPEC-U07 (điểm móc "wizard đóng"), SPEC-M02 (`privacy.air_gapped`), SPEC-D05 (Sentry project, `t.<domain>`), SPEC-D03 (không tái dùng kết nối update cho telemetry).
- Rủi ro pháp lý: chuyển dữ liệu ra nước ngoài (Sentry US/EU, Cloudflare), hồ sơ đánh giá tác động, nghĩa vụ lưu trữ tại VN (Luật 116/2025) → **Q-21**; trong lúc chờ: chỉ bật báo lỗi ở Beta với tester đã ký thỏa thuận, telemetry ẩn (REQ-D06-12).
- Rủi ro mẫu lệch: chỉ người opt-in → NFR-031 đo trên mẫu nhỏ (Q-F06-06); bổ sung đếm cục bộ trong gói chẩn đoán.
- Rủi ro kỹ thuật: crate `sentry` kéo HTTP client + integration mặc định → bật `default-features=false`, chỉ `transport` + `rustls` (Q-D06-03).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-D06-01 — Vị trí xử lý (Sentry US/EU; telemetry PostHog Cloud EU/self-host VN/SG/không làm ở 1.0), hồ sơ chuyển dữ liệu ra nước ngoài và DPIA theo Luật 91/2025 + NĐ 356/2025, Luật An ninh mạng 116/2025 → **Q-21 (Legal/PO)**. — Legal — trước Beta
- [ ] Q-D06-02 — Thời hạn lưu: 07_SEC §6 "90 ngày" vs 02_PRIVACY §7 "báo lỗi 90 ngày, thống kê 13 tháng". Spec đề xuất **DEC-146**: crash 90 ngày, sự kiện thô 90 ngày, số liệu gộp không định danh ≤ 13 tháng — Legal xác nhận. — Legal — trước Beta
- [ ] Q-D06-03 — Crate `sentry` (MIT) với `default-features=false`; HTTP client dùng chung với `literaw-app::net` (reqwest+rustls, M02 Q12). Cập nhật BOM + `cargo deny`. — Tech Lead — S9
- [ ] Q-D06-04 — 07_SEC §6 "hỏi lần crash đầu tiên" vs 05_OBS §7 "màn hình lần chạy đầu". Spec chốt **DEC-144**: hỏi 1 lần sau wizard + thông báo crash (F06) có liên kết "Bật báo lỗi…" — không hỏi bằng hộp thoại modal khi crash. — UX + PM — trước Review
- [ ] Q-D06-05 — `raw_make` (hãng máy ảnh) trong context crash và sự kiện `raw_open`: hãng là enum 7 nhóm (DEC-022), không model/serial — Legal xác nhận không phải dữ liệu cá nhân. — Legal — trước Beta
- [ ] Q-D06-06 — NFR-050 và 05_OBS §7, 04_INFRA §7 còn dẫn NĐ 13/2023; sửa theo DEC-026 khi review (không sửa trong PR spec này). — BA — trước Review
