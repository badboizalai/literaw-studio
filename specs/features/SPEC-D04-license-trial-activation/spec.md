---
id: SPEC-D04
title: License offline ed25519, dùng thử 14 ngày, API kích hoạt (Cloudflare Worker)
status: Draft
version: 0.1
owner: Tech Lead (A) · QA/Release Engineer (R — khóa, Worker) · Frontend (R — UI) · Legal (C — EULA, dữ liệu cá nhân) · PO (C — chính sách hết hạn dùng thử)
refs:
  fr: [FR-183, FR-184, FR-185, FR-186, FR-187]
  us: [US-108, US-109, US-110]
  nfr: [NFR-042, NFR-041, NFR-046, NFR-048, NFR-044]
  adr: [ADR-010]
  risk: [RISK-016, RISK-013]
  blk: [BLK-003, BLK-011]
  imp: [IMP-LIC-001, IMP-LIC-002, IMP-LIC-003]
---
# SPEC-D04 — License offline ed25519 + dùng thử + API kích hoạt (Worker)

> Thuật ngữ: Concept Clarity §2 (Offline-first). Hiến chương Điều 1.1–1.2 (kích hoạt là dịch vụ mạng *tùy chọn*), 1.4, 12.1, 12.3 (license ký số). Quyết định: ADR-010 (mua đứt, offline ed25519), DEC-135..DEC-140 (chốt khi viết spec này, xem §9). Tài liệu nguồn: `10-release-ops/03_LICENSING_DISTRIBUTION.md`, `04-architecture/07_SECURITY_PRIVACY_ARCH.md` §5, `09-devops/04_INFRA_TERRAFORM.md` §5, `09-devops/06_ENVIRONMENTS_SECRETS.md`, `07-engineering/05_API_CONTRACTS.md` §12.

## 1. Bối cảnh & mục tiêu
LiteRAW bán **mua đứt theo major** (ADR-010) cho thị trường có tỉ lệ crack cao; mục tiêu là **ma sát vừa đủ**, không bao giờ làm hại người mua thật: app SHALL chạy hoàn toàn offline sau khi có license, không bắt đăng nhập, không có kill-switch làm mất khả năng mở/chỉnh/xuất (07_SEC §5). Spec này cung cấp: (1) crate `literaw-license` xác minh chữ ký Ed25519 cục bộ (≤ 1 ms, không mạng); (2) máy trạng thái **Trial → Licensed / TrialExpired** với dùng thử 14 ngày (FR-183); (3) kích hoạt **online tùy chọn** qua Worker `api.<domain>` (domain cấu hình lúc build) để ràng buộc mềm số máy (FR-184, FR-186) và **offline bằng mã yêu cầu/mã phản hồi** cho studio không có Internet (FR-185); (4) công cụ phát hành key offline `tools/license-issuer`. Người hưởng lợi: photographer P2/P4 (US-108..110), PM (doanh thu), Support (đổi máy).

## 2. Phạm vi
- Trong phạm vi:
  - Định dạng license `license.lic` (DEC-135), payload tối thiểu dữ liệu cá nhân (DEC-136), canonical JSON (RFC 8785/JCS), xác minh `verify_strict` Ed25519, danh sách public key theo `kid`, kiểm `max_major`.
  - Trạng thái dùng thử 14 ngày: mốc bắt đầu lưu 2 nơi có HMAC, phát hiện tua đồng hồ cơ bản; chính sách sau hết hạn qua `ExportPolicy` (P12 tiêu thụ) — chỉ watermark nhẹ theo Q-20.
  - Activation token (khóa kích hoạt riêng, DEC-139) gắn `machine_hash` (DEC-138); kích hoạt/hủy kích hoạt online; kích hoạt offline challenge/response.
  - Danh sách thu hồi (CRL) ký số, tải tùy chọn (DEC-140).
  - Worker `license` (TypeScript, D1): `POST /v1/activate`, `POST /v1/deactivate`, `POST /v1/activate-offline`, `GET /v1/crl` — mã + test; **hạ tầng** (D1, route, secret binding) thuộc SPEC-D05.
  - CLI `tools/license-issuer` (ký license, ký CRL, phản hồi offline thủ công) + runbook khóa.
  - IPC `lic_*`, trang Cài đặt → Giấy phép, banner dùng thử, i18n vi/en.
- **Ngoài phạm vi (Out of scope):**
  - Thanh toán, webhook cổng thanh toán, email giao key tự động (Q-22; 03_LICENSING §5); hóa đơn điện tử.
  - Terraform cho D1/KV/route/secret (SPEC-D05); ký Authenticode (SPEC-D02); updater (SPEC-D03 — chỉ đọc `license.max_major` để báo "bản mới cần nâng cấp").
  - Vẽ watermark trong encoder (P12 sở hữu pipeline xuất; spec này chỉ định nghĩa `ExportPolicy` + nội dung/vị trí watermark).
  - Obfuscation/chống debug nâng cao, DRM, driver/rootkit (cấm theo 03_LICENSING §6).
  - Gói Studio nhiều seat quản lý tập trung, license theo tổ chức (v2).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D04-01 | Ubiquitous | Hệ thống SHALL chấp nhận license dạng văn bản `LRL1.<payload_b64url>.<sig_b64url>` (base64url không padding) — cùng nội dung ở tệp `license.lic` hoặc dán từ clipboard — trong đó `payload` là JSON canonical RFC 8785 theo `contracts/license-payload.schema.json` và `sig` là chữ ký Ed25519 64 byte trên đúng các byte payload. | ADR-010, DEC-135 |
| REQ-D04-02 | Ubiquitous | `literaw-license::verify` SHALL xác minh bằng `verify_strict` với public key chọn theo `kid` trong danh sách nhúng lúc build (≥ 2 key: hiện tại + dự phòng), SHALL từ chối payload không ở dạng canonical (byte ≠ JCS(parse(byte))), trường lạ ngoài schema, `v` ≠ 1, và `max_major` < major của app. | FR-187, NFR-042, 07_SEC §5 |
| REQ-D04-03 | Unwanted | IF license sai định dạng, sai chữ ký, `kid` không biết, không canonical, sai major, hoặc có trong CRL THEN hệ thống SHALL trả `E_LICENSE_INVALID{reason}` với `reason` ∈ {format, signature, unknown_key, non_canonical, wrong_major, revoked}, giữ nguyên trạng thái trước đó và không xóa/ghi đè license đang hợp lệ. | FR-187, Constitution 12.1 |
| REQ-D04-04 | Ubiquitous | Payload SHALL chỉ chứa `{v, lid, kid, edition, features, max_major, seats, issued}`; SHALL không chứa tên, email, số điện thoại hay giá trị băm của chúng; liên kết email↔`lid` chỉ tồn tại trong sổ phát hành offline. | NFR-042, NFR-048, DEC-136 |
| REQ-D04-05 | Event | WHEN app khởi động lần đầu chưa có license, hệ thống SHALL bắt đầu dùng thử 14 ngày đầy đủ tính năng, ghi mốc `trial_start` vào `%APPDATA%/LiteRAW/trial.json` và `HKCU\Software\LiteRAW\Trial`, mỗi bản có HMAC-SHA256 bằng khóa ngẫu nhiên 32 byte bảo vệ bởi DPAPI (CurrentUser). | FR-183, US-108, 03_LIC §4 |
| REQ-D04-06 | Unwanted | IF hai bản mốc khác nhau, một bản mất, HMAC sai, hoặc đồng hồ hệ thống lùi quá 48 giờ so với `last_seen` THEN hệ thống SHALL dùng mốc sớm nhất hợp lệ (mất cả hai → mốc = thời điểm phát hiện, không reset về đầy 14 ngày nếu đã từng có `last_seen` trong registry), ghi log `warn` và SHALL không chặn khởi động. | 03_LIC §4, DEC-137 |
| REQ-D04-07 | State | WHILE trạng thái là `trial_expired` (hoặc `revoked`), hệ thống SHALL vẫn cho mở ảnh, chỉnh, lưu sidecar, xem/xuất sidecar và preset; mọi hạn chế SHALL chỉ áp vào ảnh xuất thông qua `ExportPolicy` trả về cho P12, và SHALL không xóa hoặc khóa dữ liệu người dùng. | FR-183, ADR-010, 07_SEC §5 |
| REQ-D04-08 | Ubiquitous | `ExportPolicy` SHALL có dạng `{watermark: Option<WatermarkSpec>, max_long_edge_px: Option<u32>}`; cho cả `trial_expired` và `revoked` SHALL là watermark chữ `common.license.watermark_text` góc dưới phải, cao ≤ 3% cạnh ngắn, độ mờ 40%, `max_long_edge_px = None`; `licensed`/`trial` SHALL trả policy rỗng. | FR-183, Q-20 |
| REQ-D04-09 | Event | WHEN người dùng nạp license hợp lệ (tệp hoặc văn bản), hệ thống SHALL lưu nguyên văn vào `%APPDATA%/LiteRAW/license.lic` bằng ghi nguyên tử, chuyển trạng thái `licensed` ngay (không cần mạng, không khởi động lại), phát `app://license-changed`, trong ≤ 50 ms kể từ khi nhận văn bản. | FR-184, US-109, ADR-010 |
| REQ-D04-10 | Event | WHEN người dùng chọn "Kích hoạt online" và mạng được phép, hệ thống SHALL gửi tới `https://api.<domain>/v1/activate` đúng `{license, machine_hash, app_version}` (không gửi tên máy, tên người dùng, IP nội bộ, đường dẫn) và lưu `activation.tok` nhận về sau khi xác minh chữ ký token cục bộ; toàn bộ thao tác SHALL hoàn tất ≤ 5 s p95 khi mạng bình thường. | FR-184, FR-186, NFR-048 |
| REQ-D04-11 | Ubiquitous | `machine_hash` SHALL = base32(HMAC-SHA256(key = "literaw-act-v1" ‖ lid, msg = MachineGuid))[..26]; SHALL không dùng CPU id, MAC, serial ổ đĩa; giá trị khác nhau giữa các `lid` khác nhau trên cùng máy. | DEC-138, NFR-048 |
| REQ-D04-12 | Unwanted | IF Worker trả `seats_full` THEN hệ thống SHALL hiển thị danh sách hành động (hủy kích hoạt máy cũ từ máy đó, liên hệ hỗ trợ) với `E_LICENSE_INVALID{reason:'seats_full'}` và license vẫn giữ trạng thái `licensed` (kích hoạt online là ràng buộc mềm). | FR-186, 03_LIC §3 |
| REQ-D04-13 | Unwanted | IF mạng tắt, Air-gapped bật, timeout 10 s hoặc Worker lỗi 5xx THEN `lic_activate_online` SHALL trả `E_NETWORK_OFF{reason}` cho phép thử lại, và trạng thái license SHALL không đổi. | FR-184, 07_SEC §2 |
| REQ-D04-14 | Event | WHEN người dùng chọn "Kích hoạt offline", hệ thống SHALL tạo mã yêu cầu `LRQ1-…` (Crockford base32, nhóm 5 ký tự, ≤ 80 ký tự) mã hóa `{lid, machine_hash, nonce 8 byte, app_major}` kèm CRC; WHEN người dùng dán mã phản hồi `LRA1-…` (hoặc mở tệp `.lact`), hệ thống SHALL xác minh như token online và lưu `activation.tok` — không cần mạng trên máy đích. | FR-185, US-110 |
| REQ-D04-15 | Event | WHEN người dùng chọn "Hủy kích hoạt máy này" với mạng khả dụng, hệ thống SHALL gọi `POST /v1/deactivate`, xóa `activation.tok` khi server xác nhận, và slot SHALL được giải phóng ngay (lần `activate` từ máy khác thành công ngay sau đó). | FR-186 |
| REQ-D04-16 | Ubiquitous | Activation token SHALL được ký bằng khóa kích hoạt riêng (`akid`), khác khóa phát hành license; token chỉ có hiệu lực khi đi kèm license hợp lệ cùng `lid`; app SHALL kiểm `machine_hash` của token khớp máy hiện tại — không khớp → bỏ qua token (license vẫn `licensed`). | DEC-139, 06_ENV §2 |
| REQ-D04-17 | Optional | WHERE người dùng cho phép kiểm tra cập nhật và không bật Air-gapped, hệ thống SHALL tải `GET /v1/crl` tối đa 1 lần/30 ngày, xác minh chữ ký CRL bằng khóa phát hành, và chỉ áp `revoked` cho `lid` có trong CRL; lỗi tải CRL SHALL bị bỏ qua im lặng. | 07_SEC §5, DEC-140 |
| REQ-D04-18 | Ubiquitous | Hệ thống SHALL không có kiểm tra định kỳ bắt buộc với server và không có grace: license hợp lệ, cùng token hợp lệ nếu có, SHALL có hiệu lực vô thời hạn offline; không tính năng chỉnh/xuất nào phụ thuộc kết nối tới `api.<domain>`. | ADR-010, NFR-046, DEC-140 |
| REQ-D04-19 | Event | WHEN Worker nhận `POST /v1/activate`, Worker SHALL xác minh chữ ký license bằng public key phát hành, từ chối `lid` có trong bảng thu hồi, đếm activation của `lid` (giới hạn `seats` trong payload), idempotent cho cùng `(lid, machine_hash)`, ký token bằng khóa kích hoạt và trả `200 {token}`; lỗi trả mã máy đọc được theo `contracts/activation-api.openapi.yaml`. | FR-184, FR-186, 04_INFRA §5 |
| REQ-D04-20 | Ubiquitous | Worker SHALL chỉ lưu `{lid, edition, seats, status, created_at}` và `{lid, machine_hash, activated_at, last_seen}`; SHALL không ghi log body request, IP hay User-Agent vào D1 hoặc log ứng dụng; rate limit 10 yêu cầu/phút theo `lid` và 60/phút theo IP (chỉ trong bộ nhớ đếm, không lưu IP). | NFR-048, NFR-042, RISK-013 |
| REQ-D04-21 | Ubiquitous | `tools/license-issuer` SHALL chạy hoàn toàn offline, đọc khóa riêng từ tệp mã hóa (`age`) hoặc thiết bị PKCS#11, cho người vận hành cấp license thủ công trong 1.0, ký CRL và mã phản hồi offline; SHALL ghi sổ phát hành cục bộ (`lid`, email, đơn hàng, ngày) không bao giờ commit vào repo. | IMP-LIC-002, 06_ENV §2 |
| REQ-D04-22 | Ubiquitous | Mã nguồn repo, CI, Worker SHALL không chứa khóa riêng phát hành license; CI SHALL quét (`gitleaks` + rule riêng cho tiền tố khóa) và fail nếu phát hiện. | 06_ENV §2–3, NFR-041 |
| REQ-D04-23 | Event | WHEN trạng thái là `trial` còn ≤ 3 ngày hoặc `trial_expired`, UI SHALL hiển thị banner không chặn (i18n vi/en) với số ngày còn lại theo định dạng locale, nút "Nhập license" và "Mua"; banner SHALL đóng được và không hiện lại trong cùng ngày. | FR-183, US-108 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D04-01** (REQ-D04-01, -02) — Given bộ test vector `contracts/test-vectors.md` (khóa test cố định), When gọi `verify` cho từng vector hợp lệ, Then trả đúng `Claims` (lid, edition, features, max_major, seats); vector RFC 8032 §7.1 TEST 1–3 qua lớp ed25519 cho đúng kết quả.
  - Kiểm chứng: TC-UNIT-LIC-001, TC-UNIT-LIC-002
- **AC-D04-02** (REQ-D04-02, -03) — Given license hợp lệ, When đảo 1 bit ở bất kỳ vị trí nào của payload hoặc chữ ký (proptest 10 000 ca), đổi thứ tự khóa JSON, thêm khoảng trắng, thêm trường lạ, đổi `kid`, đặt `max_major=0`, Then 100% bị từ chối với `reason` tương ứng và trạng thái trước đó giữ nguyên; chữ ký malleable/khóa small-order bị `verify_strict` từ chối.
  - Kiểm chứng: TC-UNIT-LIC-003, TC-UNIT-LIC-004
- **AC-D04-03** (REQ-D04-04) — Given schema payload, When chạy kiểm schema + quét mẫu PII (email, `@`, sha256 hex 64 ký tự ngoài `lid`), Then schema `additionalProperties:false` và không trường nào ngoài 8 trường; `license-issuer` từ chối tham số `--name`/`--email` đưa vào payload.
  - Kiểm chứng: TC-UNIT-LIC-005
- **AC-D04-04** (REQ-D04-05, -06) — Given máy sạch, When khởi động lần đầu, Then `lic_get_status().state='trial'`, `trialDaysLeft=14`, có 2 bản mốc HMAC hợp lệ; Given xóa `trial.json`, sửa HMAC registry, hoặc lùi đồng hồ 3 ngày (clock giả), When khởi động, Then dùng mốc sớm nhất, không tăng số ngày còn lại, app khởi động bình thường và log `warn`.
  - Kiểm chứng: TC-UNIT-LIC-006, TC-INT-LIC-001
- **AC-D04-05** (REQ-D04-07, -08) — Given `trial_expired` hoặc `revoked`, When mở ảnh, chỉnh, lưu sidecar, xuất 1 JPEG, Then mọi thao tác thành công, sidecar được ghi, ảnh xuất có watermark đúng vị trí/kích thước theo `ExportPolicy` ở độ phân giải đã chọn, ảnh gốc không đổi (hash); Given `licensed`, Then `ExportPolicy` rỗng.
  - Kiểm chứng: TC-UNIT-LIC-007, TC-INT-LIC-002
- **AC-D04-06** (REQ-D04-09) — Given trạng thái `trial`, When `lic_activate_text` với license hợp lệ, Then ≤ 50 ms trạng thái `licensed`, `license.lic` được ghi nguyên tử (giả lập crash giữa ghi → tệp cũ hoặc mới, không hỏng), event `app://license-changed` phát 1 lần, không có kết nối mạng nào (proxy đếm = 0).
  - Kiểm chứng: TC-INT-LIC-003, TC-PERF-LIC-001
- **AC-D04-07** (REQ-D04-10, -11, -16) — Given mock Worker (`wiremock`) và license `seats=2`, When kích hoạt online, Then body request chỉ có 3 trường cho phép (so khớp schema chặt), `machine_hash` 26 ký tự, khác nhau với 2 `lid` khác nhau trên cùng máy; token sai chữ ký hoặc khác `machine_hash` bị bỏ qua; thời gian ≤ 5 s p95 (mock trễ 300 ms).
  - Kiểm chứng: TC-INT-LIC-004, TC-UNIT-LIC-008
- **AC-D04-08** (REQ-D04-12, -13) — Given mock trả `409 seats_full`, `503`, timeout 11 s, hoặc Air-gapped, When kích hoạt online, Then lần lượt `E_LICENSE_INVALID{seats_full}`, `E_NETWORK_OFF{server}`, `E_NETWORK_OFF{timeout}`, `E_NETWORK_OFF{air_gapped}` (không mở socket), và `lic_get_status().state` không đổi.
  - Kiểm chứng: TC-INT-LIC-005
- **AC-D04-09** (REQ-D04-14) — Given máy đích bị chặn mạng, When tạo mã yêu cầu, xử lý bằng `license-issuer offline-respond` trên máy khác, dán mã phản hồi, Then mã yêu cầu ≤ 80 ký tự, sai 1 ký tự bị CRC phát hiện, token lưu thành công, proxy đếm 0 kết nối từ máy đích.
  - Kiểm chứng: TC-INT-LIC-006, TC-UNIT-LIC-009
- **AC-D04-10** (REQ-D04-15, -19) — Given Worker chạy trong Miniflare/`wrangler dev` với D1 cục bộ, When activate máy A, B (seats=2), activate C, deactivate A, activate C, Then kết quả 200, 200, 409, 200, 200; activate A lặp lại trước khi deactivate trả cùng token (idempotent); license chữ ký giả hoặc `lid` bị thu hồi → 403.
  - Kiểm chứng: TC-INT-LIC-007
- **AC-D04-11** (REQ-D04-17, -18) — Given `updates.auto_check=false` hoặc Air-gapped, When chạy 60 ngày (clock giả), Then 0 request CRL và license vẫn `licensed`; Given cho phép mạng và CRL ký đúng chứa `lid`, Then state `revoked` và áp REQ-D04-07; CRL chữ ký sai bị bỏ qua.
  - Kiểm chứng: TC-INT-LIC-008, TC-UNIT-LIC-010
- **AC-D04-12** (REQ-D04-20) — Given test Worker, When gửi 100 request, Then bảng D1 chỉ có cột đúng schema `contracts/worker-d1.sql`; log Worker (console capture) không chứa IP, User-Agent hay chuỗi license đầy đủ; request thứ 11 trong 1 phút cùng `lid` nhận 429.
  - Kiểm chứng: TC-INT-LIC-009
- **AC-D04-13** (REQ-D04-21, -22) — Given repo + bundle Worker + artefact CI, When chạy `gitleaks` và rule `LRSK1-` (tiền tố khóa riêng), Then 0 phát hiện; Given `license-issuer` không có tệp khóa, Then thoát mã ≠ 0, không tạo khóa ngầm.
  - Kiểm chứng: TC-INT-LIC-010, TC-UNIT-LIC-011
- **AC-D04-14** (REQ-D04-23) — Given trial còn 3 ngày (vi), When mở app, Then banner "Còn 3 ngày dùng thử" hiển thị, đóng được, không hiện lại trong ngày; đổi sang en hiển thị "3 days left"; Given `trial_expired`, banner nêu rõ "Bạn vẫn mở, chỉnh và lưu được mọi ảnh".
  - Kiểm chứng: TC-E2E-LIC-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| `verify` license + token | ≤ 1 ms p99 (Tier C) | criterion | TC-PERF-LIC-001 |
| Ảnh hưởng thời gian khởi động | ≤ 5 ms (đọc 3 tệp + registry + verify), không I/O mạng | trace span `license.load` | TC-PERF-LIC-001 |
| Kích hoạt online | ≤ 5 s p95 (FR-184), timeout cứng 10 s | integration mock + staging | TC-INT-LIC-004 |
| Worker `/v1/activate` | ≤ 150 ms p95 thời gian xử lý (không tính mạng) | `wrangler dev` bench | TC-PERF-LIC-002 |
| RAM | ≤ 1 MB thêm vào RAM idle | `bench/idle_ram` | TC-PERF-LIC-001 |
| Kết nối mạng khi không kích hoạt online | 0 | proxy đếm | TC-INT-LIC-003 |
| Độ chính xác màu | Không áp dụng (watermark không đổi màu phần còn lại của ảnh) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới (DEC-007): `common.license.{state_trial,state_licensed,state_expired,state_revoked,days_left,watermark_text,banner_trial,banner_expired,activated,seats_full,offline_request_title,offline_request_body,offline_response_label,deactivate_confirm,data_safe_note}`; tool-leaf đủ 4 trường: `common.settings.license.{enter_key,activate_online,activate_offline,deactivate}`; lỗi dùng `common.error.license_invalid` / `common.error.network_off` (DEC-011) với `reason` chèn qua key con `common.error.license_reason.<reason>`.
- Mục sổ hướng dẫn: `12-cau-hoi-thuong-gap#kich-hoat-giay-phep`, `#kich-hoat-offline`, `#doi-may`, `#het-han-dung-thu` (Content bổ sung heading, vi + en cùng anchor — DEC-102).
- Văn phong: không đe dọa, không dùng từ "lậu"; luôn nhắc "Ảnh và chỉnh sửa của bạn không bao giờ bị khóa".
- A11y: mã yêu cầu/phản hồi hiển thị font monospace, nút "Sao chép", ô nhập chấp nhận dán có khoảng trắng/gạch nối; banner có `role="status"`; mọi hộp thoại có focus trap, Esc đóng.

## 7. Dữ liệu & hợp đồng
- `contracts/license_types.rs` — API Rust `literaw-license`: `Claims`, `LicenseText`, `verify`, `KeyRing`, `TrialStore`, `LicenseState`, `ExportPolicy`, `ActivationToken`, `OfflineRequest`, `machine_hash`.
- `contracts/license-payload.schema.json` — payload license + token + CRL (JSON Schema 2020-12).
- `contracts/activation-api.openapi.yaml` — API Worker v1.
- `contracts/worker-d1.sql` — schema D1 (thay bản trong 04_INFRA §5).
- `contracts/test-vectors.md` — vector cố định (khóa test công khai, chỉ dùng test).
- IPC (đăng ký theo SPEC-F04; thay §12 của 05_API_CONTRACTS): `lic_get_status` → `{state:'trial'|'licensed'|'trial_expired'|'revoked', edition?, features[], maxMajor?, trialDaysLeft?, activated:boolean, exportPolicy}`; `lic_activate_text{text}`, `lic_activate_file{path}`; `lic_activate_online` (không tham số — dùng license đã lưu; **bỏ** `{orderId,email}`); `lic_offline_request` → `{code}`; `lic_offline_complete{code}`; `lic_deactivate`; event `app://license-changed`.
- Tệp cục bộ: `%APPDATA%/LiteRAW/license.lic`, `activation.tok`, `trial.json`, `crl.json`; registry `HKCU\Software\LiteRAW\Trial`. Gói chẩn đoán F06 SHALL loại trừ cả 4 tệp (REQ-F06-14 đã loại `.lic`; bổ sung `.tok`, `trial.json`, `crl.json`).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-D01 (installer: registry key, gỡ cài đặt **không** xóa license/trial), SPEC-F04 (IPC, `IpcError.details`), SPEC-F05 (i18n), SPEC-F06 (log đã che), SPEC-P12 (tiêu thụ `ExportPolicy`), SPEC-D05 (D1/route/secret của Worker), SPEC-D03 (đọc `max_major` để chặn đề nghị cập nhật sang major chưa mua).
- Rủi ro: lộ khóa phát hành = sinh key giả (06_ENV) → khóa offline 2 người giữ, `kid` xoay vòng, app nhúng ≥ 2 public key; lộ khóa kích hoạt chỉ cho phép tạo token cho license đã hợp lệ (tác động thấp).
- Rủi ro: crack bằng patch binary (RISK-016) → chấp nhận; kiểm tại nhiều điểm (khởi động, export) nhưng không phạt người dùng.
- Rủi ro: `MachineGuid` đổi khi cài lại Windows → người dùng cần hủy/reset (03_LIC §3: thao tác thủ công qua support; mức reset chờ cổng Q-D04-08).
- Rủi ro: Workers WebCrypto Ed25519 — cần xác minh khả dụng trong runtime hiện hành; phương án dự phòng: `@noble/ed25519` (MIT) bundle trong Worker.
- Dependency theo Q-D04-03: ưu tiên crate trong Cargo.lock, chỉ thêm crate vào BOM khi `cargo deny check` đạt. Canonicalizer nhỏ theo schema thay cho dependency `serde_jcs`.

## 9. Câu hỏi mở

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02 (CHG-0114, DEC-181).

- [x] Q-D04-01 — Hết dùng thử và `revoked` cùng áp watermark nhẹ, không giới hạn độ phân giải. Tệp và chỉnh sửa của người dùng luôn truy cập được.
- [x] Q-D04-02 — DEC-135/DEC-136 là chuẩn cho `license.lic`, payload và KeyRing. Đồng bộ 03_LICENSING và 07_SEC §5.
- [x] Q-D04-03 — Ưu tiên phiên bản crate đã có trong `Cargo.lock`. Có thể bổ sung crate vào BOM theo Điều 8 khi `cargo deny check` đạt. Tự viết canonicalizer nhỏ theo schema; không thêm `serde_jcs`.
- [x] Q-D04-04 — TC-INT-UPD-009 theo DEC-140: license hợp lệ dùng offline vô thời hạn, không grace.
- [x] Q-D04-05 — Cấp khóa thủ công bằng `license-issuer` trong 1.0, kể cả GA. Webhook thanh toán hoãn sau 1.0.
- [x] Q-D04-07 — Host API `api.<domain>`, domain lấy từ cấu hình lúc build (DEC-141).

**Điều kiện duyệt đặc tả:** REQ-D04-14 và codec LRQ1 của plan §2.5 không thể đồng thời giữ dữ liệu hiện tại, nhóm 5 và giới hạn 80 ký tự. Bố cục hiện tại (16 + 16 + 8 + 1 + 2 byte) cần 69 ký tự base32, 13 dấu phân nhóm và tiền tố `LRQ1-` dài 5 ký tự, tổng 87. Giữ đủ 130 bit của `machine_hash` cần 88 ký tự. **SPEC-D04 giữ Draft**; chờ quyết định về hợp đồng LRQ1 ở CHG-0114.

## 10. Cổng trước phát hành

Sau khi spec được duyệt, có thể viết mã và kiểm bằng dữ liệu giả. Chưa đóng cổng tương ứng thì chưa phát hành hay triển khai.

| Cổng mở | Chủ trì | Chặn |
|---|---|---|
| Q-D04-06 / BLK-011 — phân loại `machine_hash` và sổ email↔`lid`, căn cứ xử lý, thời hạn lưu và nội dung chính sách riêng tư | Legal + PM | Beta và GA có cấp phát hoặc kích hoạt license; triển khai Worker với dữ liệu thật |
| Q-D04-08 — điều khoản thu hồi trong EULA và đề xuất giới hạn reset 3 lần/năm | Legal | Beta và GA có license |
| BLK-003 — pháp nhân, tên miền và tài khoản Cloudflare phục vụ cấp phép | PO + QA/Release Engineer | Triển khai API thật cho Beta và GA |
