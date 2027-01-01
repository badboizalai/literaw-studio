---
id: SPEC-D03
title: Auto-update — Tauri updater, chữ ký minisign, kênh stable/beta, staged rollout, rollback
status: Approved
version: 0.2
owner: QA/Release Engineer (R) · Tech Lead (A)
refs:
  fr: [FR-188, FR-189, FR-190, FR-191, FR-192]
  us: [US-111, US-112]
  nfr: [NFR-041, NFR-046, NFR-047, NFR-048, NFR-067]
  adr: [ADR-009]
  imp: [IMP-UPD-001, IMP-PKG-004]
---
# SPEC-D03 — Auto-update: Tauri updater, minisign, kênh, rollback

> Hiến chương Điều 1.2 (update là dịch vụ mạng **tùy chọn**, tắt được), 1.4 (không gửi định danh/đường dẫn), 2.3 (không mất dữ liệu khi cập nhật/rollback), 3.4 (không chặn UI), 12.3 (chỉ cài installer đã ký; không thực thi mã chưa ký từ mạng). Thiết kế nguồn: `docs/09-devops/03_AUTO_UPDATE.md`, `01_CI_CD.md` §4, `06_ENVIRONMENTS_SECRETS.md` §2, §4 (khoá minisign, xoay khoá), `04-architecture/07_SECURITY_PRIVACY_ARCH.md` §4. Phụ thuộc SPEC-D01 (installer passive, `/UPDATE`, `/ROLLBACK`, `AppPaths`), SPEC-D02 (Authenticode, `.sig` tính sau cùng), SPEC-D05 (triển khai Worker/R2/KV, hostname theo DEC-141), SPEC-D04 (`max_major`). Quyết định áp dụng: DEC-127, DEC-128, DEC-129, DEC-130, DEC-141, DEC-162; phê duyệt qua CHG-0108.

## 1. Bối cảnh & mục tiêu
Beta cần phát hành bản mới thường xuyên tới 30–50 tester (`05_E2E_UAT_PLAN`), và sau 1.0 mọi bản vá phải tới người dùng mà không bắt họ tải tay. Nhưng photographer đang giao ảnh cho khách **không được** bị app tự khởi động lại giữa buổi export, cũng không được rơi vào bản lỗi mà không quay lại được. Spec này dựng đường cập nhật an toàn hai lớp (minisign trong manifest + Authenticode trên installer), không chặn khởi động, không gửi định danh, có kênh beta, có staged rollout + kill switch phía server và rollback cục bộ 1 phiên bản phía client. Toàn bộ hành vi được kiểm bằng **mock update server** chạy trong CI.

## 2. Phạm vi
- Trong phạm vi:
  - Module client `literaw-app::update` (cổng mạng đặt trong `literaw-app::net::update` theo allowlist và Air-gapped — 07_SEC §2) dùng `tauri-plugin-updater` 2.x từ Rust (không gọi từ webview).
  - Kiểm tra: 30 s sau khởi động + mỗi 24 h + nút thủ công; bật/tắt (`updates.auto_check`); tôn trọng `privacy.air_gapped`.
  - Kênh `stable`/`beta` (`updates.channel`), không tự hạ cấp khi đổi kênh.
  - Xác minh: chữ ký minisign (danh sách ≤ 2 pubkey chọn theo key id — xoay khoá), Authenticode của installer tải về, chặn hạ cấp/phiên bản bị chặn, giới hạn `max_major` license qua trait tiêm từ SPEC-D04.
  - Tải nền dùng khung job F04 (`JobKind::Download` / `"download"`, `job://progress`, huỷ được qua `job_cancel`, gắn `jobId` trong `app://update-state`), tiếp tục/thử lại khi đứt mạng; cài khi người dùng đồng ý hoặc khi thoát; hoãn khi đang export/batch/tải model hoặc còn chỉnh sửa chưa ghi; flush autosave trước khi cài.
  - Ghi chú phát hành vi/en, màn hình "Có gì mới" sau cập nhật (FR-192).
  - Rollback cục bộ về đúng 1 phiên bản trước từ installer đã ký lưu trong kho `updates/previous/` khi cập nhật qua updater (FR-190, DEC-129, quyết định Q-19).
  - Worker `update` (mã nguồn TypeScript): chọn manifest theo kênh, staged rollout theo bucket 0–99, `blocked_versions`, kill switch; bỏ trường nội bộ trước khi trả client.
  - Bước release: ký `.sig` sau Authenticode (trước `SHA256SUMS.txt`), sinh `latest.json`, upload R2, promote manifest (rollout 10 % → 30 % → 100 %), workflow `update-promote` thủ công.
  - Mock update server `tools/update-mock` + bộ kịch bản integration/E2E.
  - Bản portable: chỉ thông báo kèm liên kết tải zip (REQ-D01-16).
- **Ngoài phạm vi (Out of scope):**
  - **Hoãn sau v1:** Delta update (`bsdiff`/`zstd` patch) và tách component pack (DEC-130); tự động tải nền installer của phiên bản trước sau khi cài tay từ web (v1 chỉ giữ installer đã tải qua updater trong `updates/previous/`, kho trống thì vô hiệu mục rollback kèm giải thích).
  - Tự động cài ngầm không có xác nhận người dùng (trái Hiến chương 2.3, DEC-130).
  - Terraform/route/binding/KV/R2 cho Worker (SPEC-D05); D03 chỉ sở hữu mã Worker + schema dữ liệu KV.
  - Ký Authenticode và job verify (SPEC-D02); installer/uninstaller (SPEC-D01).
  - Tải/cập nhật model AI (SPEC-M02); CRL license (SPEC-D04 — chỉ dùng chung lịch kiểm tra).
  - Gửi sự kiện `update_failed` lên telemetry (SPEC-D06 — chỉ khi opt-in); D03 chỉ ghi log cục bộ và phát sự kiện nội bộ.
  - Trang Settings tổng thể (SPEC-U09) — D03 đăng ký mục `updates` (`order: 90`) vào `SettingsRegistry`, cung cấp 4 control và IPC.
  - Migration dữ liệu khi lên/xuống phiên bản (SPEC-P13 sidecar, U02 SQLite); D03 chỉ gọi hook và cảnh báo. Không chạm `params.schema.json` (SPEC-P02) hay node đồ thị ảnh.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D03-01 | Event | WHEN app khởi động với `updates.auto_check = true` và không ở Air-gapped, hệ thống SHALL kiểm tra cập nhật lần đầu sau 30 s ở luồng nền, rồi mỗi 24 h khi app còn chạy; lần kiểm tra SHALL không chặn khởi động hay luồng UI (≤ 2 ms trên main thread). | FR-188, US-111, Constitution 3.4 |
| REQ-D03-02 | State | WHILE `updates.auto_check = false` hoặc `privacy.air_gapped = true`, hệ thống SHALL không mở bất kỳ kết nối nào tới `updates.<domain>`/`dl.<domain>`; nút "Kiểm tra cập nhật" thủ công SHALL vẫn hoạt động (trừ Air-gapped) và chỉ gửi đúng 1 yêu cầu khi người dùng bấm. | FR-188, US-111, Constitution 1.2, NFR-046 |
| REQ-D03-03 | Ubiquitous | Yêu cầu kiểm tra SHALL là `GET https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}` (DEC-127, hostname theo DEC-141 từ `config/<env>.toml`) với header duy nhất ngoài chuẩn là `X-Install-Bucket: <0..99>`; SHALL NOT gửi install id, license id, machine hash, đường dẫn, ngôn ngữ hay thông tin phần cứng; User-Agent cố định `LiteRAW/<version>`. | NFR-048, Constitution 1.4, DEC-128 |
| REQ-D03-04 | Ubiquitous | `X-Install-Bucket` SHALL = `u16_le(blake3("literaw-bucket-v1" ‖ install_uuid)[0..2]) mod 100`, với `install_uuid` là UUID v4 ngẫu nhiên tạo lần đầu, chỉ lưu cục bộ trong `AppPaths::data_local/updates/state.json` (không phơi qua `settings_get`, loại khỏi gói chẩn đoán F06) và không bao giờ gửi đi. | 03_AUTO_UPDATE §5, DEC-128 |
| REQ-D03-05 | Event | WHEN server trả 200 với manifest hợp lệ theo `contracts/update-manifest.schema.json` mà `version` > phiên bản hiện tại (SemVer, tiền phát hành theo kênh), hệ thống SHALL phát `app://update-state {state: "available", version, notes, size}` (≤ 16 KB, `size: Option<u32>`) với ghi chú theo ngôn ngữ UI (`notes` vi, `notes_en` en, thiếu → dùng bản còn lại); WHEN 204, hệ thống SHALL ghi `up_to_date` và không hiển thị gì (trừ kiểm tra thủ công). | FR-188, FR-192, DEC-162 |
| REQ-D03-06 | Unwanted | IF manifest có `version` ≤ phiên bản hiện tại, nằm trong `updates.skipped_versions`, hoặc trùng `rolled_back_from` THEN hệ thống SHALL coi như không có cập nhật (không bao giờ hạ cấp qua updater). | 03_AUTO_UPDATE §6, DEC-129 |
| REQ-D03-07 | Unwanted | IF bản mới có major > `license.max_major` (đọc qua trait `LicenseMajorLimit` tiêm từ SPEC-D04 khi license ở trạng thái `licensed`) THEN hệ thống SHALL không tải/cài, và SHALL phát `needs_license_upgrade` và hiển thị thông báo "Bản {version} cần giấy phép nâng cấp" kèm liên kết thông tin. | SPEC-D04, ADR-010 |
| REQ-D03-08 | Event | WHEN người dùng chọn "Cập nhật", hệ thống SHALL tải installer qua khung job F04 (`JobKind::Download` / `"download"`, `job://progress`, huỷ được qua `job_cancel`, gắn `jobId` trong `app://update-state`) vào `AppPaths::data_local/updates/pending/`; khi đứt mạng SHALL thử lại tối đa 3 lần (backoff 5/30/120 s) dùng HTTP Range nếu server hỗ trợ, rồi báo lỗi có thể thử lại; tệp dở SHALL không bao giờ được thực thi. | FR-189, TC-INT-UPD-003, SPEC-F04 |
| REQ-D03-09 | Ubiquitous | Trước khi cài, hệ thống SHALL xác minh (a) chữ ký minisign trong manifest trên đúng các byte đã tải, bằng pubkey nhúng trong binary có key id khớp chữ ký (tối đa 2 pubkey — hiện tại + kế tiếp), và (b) chữ ký Authenticode của tệp `Valid` với nhà phát hành thuộc allowlist biên dịch sẵn (SPEC-D02); thiếu một trong hai SHALL coi là lỗi xác minh. | NFR-041, Constitution 12.3, DEC-127 |
| REQ-D03-10 | Unwanted | IF xác minh chữ ký thất bại, manifest sai schema, URL tải không thuộc `dl.<domain>` (hoặc `127.0.0.1` khi `LITERAW_ENV=test`), hoặc kích thước tệp > `size` khai báo hay > 2 × kích thước installer hiện hành THEN hệ thống SHALL xoá tệp tải, không chạy gì, ghi log `warn`, trả mã IPC `E_UPDATE_SIGNATURE` (SPEC-F04, kèm `params.reason`) cùng `UpdateFailure::{Signature\|Manifest}` trong `app://update-state`, hiển thị lỗi i18n, và chặn phiên bản đó tới lần khởi động sau. | NFR-041, 07_SEC §4, TC-INT-UPD-002 |
| REQ-D03-11 | Unwanted | IF server lỗi 5xx, timeout (10 s kết nối, 30 s đọc manifest), DNS lỗi hoặc offline THEN hệ thống SHALL ghi `info`, thử lại ở chu kỳ kế tiếp, và SHALL không hiển thị lỗi với kiểm tra tự động (chỉ báo `E_NETWORK_OFF` khi kiểm tra thủ công); mọi tính năng chỉnh/xuất SHALL không bị ảnh hưởng. | NFR-046, TC-INT-UPD-004 |
| REQ-D03-12 | State | WHILE có job export/batch/tải model đang chạy hoặc ảnh có thay đổi chưa ghi sidecar, hệ thống SHALL hoãn cài (nút "Cài và khởi động lại" chuyển thành "Cài sau khi xong"), và SHALL tự cài khi các job kết thúc chỉ nếu người dùng đã chọn như vậy. | FR-189, TC-INT-UPD-011, Constitution 2.3 |
| REQ-D03-13 | Event | WHEN người dùng xác nhận cài (ngay hoặc "Cài khi thoát"), hệ thống SHALL: flush autosave sidecar (SPEC-P13 `SidecarWriter`), dừng tiến trình con (`--thumb-decoder`, `--crash-monitor`), sao lưu installer phiên bản hiện tại vào kho rollback `updates/previous/` nếu sẵn có từ lần cập nhật trước (REQ-D03-17), rồi chạy installer đã xác minh với `/P /UPDATE` và thoát app; installer SHALL khởi động lại app sau khi cài xong. | FR-189, NFR-067, DEC-130, REQ-D01-13 |
| REQ-D03-14 | Unwanted | IF installer thoát mã khác 0, người dùng từ chối UAC (cài per-machine), hoặc app mới không khởi động được tới `app_ready` trong 60 s ở lần chạy đầu THEN phiên bản cũ SHALL còn dùng được (installer chưa ghi đè, hoặc rollback cục bộ được đề nghị ở lần chạy kế tiếp), và lỗi SHALL được ghi log + hiển thị. | FR-189, NFR-067 |
| REQ-D03-15 | Event | WHEN app chạy lần đầu sau khi phiên bản thay đổi (so `last_run_version` trong `updates/state.json`), hệ thống SHALL gọi hook migration đã đăng ký (cache/SQLite — chủ sở hữu tương ứng), và hiển thị màn hình "Có gì mới" với ghi chú đã lưu khi tải (đúng locale), đóng được bằng Esc. | FR-192, 03_AUTO_UPDATE §8 |
| REQ-D03-16 | Event | WHEN người dùng đổi `updates.channel` từ `beta` sang `stable`, hệ thống SHALL giữ phiên bản đang cài và chỉ đề nghị cập nhật khi bản stable > phiên bản hiện tại; đổi kênh SHALL không xoá settings, preset, cache hay license. | FR-191, US-112 |
| REQ-D03-17 | Optional | WHERE kho rollback `updates/previous/` chứa installer đã ký của **đúng phiên bản trước** (được lưu lại khi cập nhật qua updater), hệ thống SHALL cho phép "Quay lại phiên bản {prev}" trong Settings: xác minh lại Authenticode + sha256 đã ghi, cảnh báo về sidecar ghi bởi bản mới (mở read-only ở bản cũ theo SPEC-P13), rồi chạy installer với `/P /UPDATE /ROLLBACK` — hoạt động hoàn toàn không cần mạng. | FR-190, NFR-067, DEC-129 |
| REQ-D03-18 | State | WHILE app chạy ở chế độ portable (`AppPaths::portable`, REQ-D01-16), updater SHALL chỉ kiểm tra và thông báo kèm liên kết tải zip; SHALL NOT tải hay chạy installer, và SHALL ẩn rollback. | 02_PACKAGING §5, REQ-D01-16 |
| REQ-D03-19 | Event | WHEN Worker `update` nhận yêu cầu, Worker SHALL đọc manifest kênh từ KV `literaw-config-<env>`, trả 204 nếu: không có manifest, `version` thuộc `blocked_versions`, `current_version` ≥ `version`, `current_version` không phải SemVer hợp lệ, hoặc `bucket ≥ rollout_percent`; ngược lại trả 200 với manifest client đã loại `channel`, `rollout_percent`, `blocked_versions`, `min_supported_version`, `audit`, kèm `Cache-Control: public, max-age=60` và `Vary: X-Install-Bucket`. | 03_AUTO_UPDATE §4–5, DEC-127 |
| REQ-D03-20 | Ubiquitous | Worker `update` SHALL không ghi log hay lưu IP, User-Agent hay bucket theo từng yêu cầu (chỉ đếm tổng theo kênh/phiên bản/mã trạng thái); thiếu hoặc sai `X-Install-Bucket` SHALL được coi là bucket 99 (nhận bản mới muộn nhất). | NFR-048, DEC-128 |
| REQ-D03-21 | Event | WHEN `release.yml` tạo artefact cho tag `v*`, hệ thống SHALL ký minisign (`tauri signer sign`) **sau** Authenticode và trước `SHA256SUMS.txt` trên đúng tệp sẽ phát hành, sinh `latest.json` theo schema (notes vi/en từ `CHANGELOG`), upload lên R2 dưới `v<version>/`, và cập nhật manifest kênh với `rollout_percent` = 10 (stable) hoặc 100 (beta); job `publish` chỉ chạy sau `verify-signatures` (SPEC-D02) và giữ nguyên job `models` hiện hữu. | 01_CI_CD §4, IMP-PKG-004 |
| REQ-D03-22 | Event | WHEN Release Engineer chạy workflow `update-promote` (thủ công, environment `production`), hệ thống SHALL đặt `rollout_percent` ∈ {0, 10, 30, 100} hoặc thêm/xoá `blocked_versions` cho một kênh, ghi audit (ai, khi nào, giá trị cũ/mới) và có hiệu lực với client trong ≤ 5 phút. | 03_AUTO_UPDATE §5–6 |
| REQ-D03-23 | Ubiquitous | Khoá riêng minisign SHALL chỉ nằm trong secret environment `production` + 2 bản sao offline mã hoá; pubkey hiện tại và kế tiếp SHALL được commit ở `packaging/updater-pubkeys/` và nhúng vào binary lúc build; xoay khoá SHALL theo quy trình "bản cầu nối" (`06_ENVIRONMENTS_SECRETS` §4). | 06_ENVIRONMENTS_SECRETS §2, §4 |
| REQ-D03-24 | Ubiquitous | Hệ thống SHALL có mock update server `tools/update-mock` phục vụ các kịch bản trong `contracts/mock-server-scenarios.md` (manifest hợp lệ, 204, chữ ký sai, body bị sửa, key id lạ, hạ cấp, chặn, rollout, 5xx/timeout, đứt kết nối giữa chừng, installer không Authenticode), dùng được cho integration test Rust và E2E cài thật trên `windows-latest` với khoá test sinh trong CI. | TC-INT-UPD-001…007 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D03-01** (REQ-D03-01, REQ-D03-05) — Given mock trả manifest 0.0.2 cho app 0.0.1, When khởi động, Then không có yêu cầu nào trước 30 s, yêu cầu đầu ở giây 30 (±2 s, clock giả), UI nhận `app://update-state{available}` (≤ 16 KB) với ghi chú đúng locale (vi → `notes`, en → `notes_en`); thời gian khởi động không đổi so với khi tắt update (±3 %).
  - Kiểm chứng: TC-INT-UPD-001, TC-UNIT-UPD-004
- **AC-D03-02** (REQ-D03-02) — Given `updates.auto_check=false`, When chạy 48 h (clock giả) qua proxy ghi, Then 0 kết nối tới mọi host updater; When bấm "Kiểm tra cập nhật", Then đúng 1 yêu cầu; Given `privacy.air_gapped=true`, Then nút bị vô hiệu với tooltip giải thích và 0 kết nối.
  - Kiểm chứng: TC-INT-UPD-007
- **AC-D03-03** (REQ-D03-03, REQ-D03-04, REQ-D03-20) — Given mock ghi toàn bộ request, When kiểm tra, Then URL đúng mẫu, header gồm `X-Install-Bucket` ∈ [0, 99], không chứa UUID/`lid`/đường dẫn/locale; `settings_get` không chứa `install_uuid`; với 10 000 UUID ngẫu nhiên, phân bố bucket đều (χ² p > 0,01); Worker unit test: thiếu header → bucket 99, không có lời gọi `console.log` chứa IP.
  - Kiểm chứng: TC-UNIT-UPD-005, TC-UNIT-UPD-008
- **AC-D03-04** (REQ-D03-06, REQ-D03-07) — Given mock trả 0.0.1 cho app 0.0.2 (downgrade), hoặc phiên bản người dùng đã bỏ qua, hoặc phiên bản vừa rollback khỏi, Then trạng thái `up_to_date`; Given `LicenseMajorLimit` trả `Some(1)` và manifest 2.0.0, Then không tải, trạng thái `needs_license_upgrade` và thông báo "cần giấy phép nâng cấp".
  - Kiểm chứng: TC-INT-UPD-005, TC-UNIT-UPD-001
- **AC-D03-05** (REQ-D03-08) — Given mock cắt kết nối ở 40 % lần tải đầu, When tải, Then job chạy với `JobKind::Download` (`"download"`), lần thử 2 dùng Range tiếp tục và hoàn tất; Given mock luôn cắt, Then sau 3 lần báo lỗi thử lại được, `pending/` không còn tệp `.part` nào được thực thi; job huỷ được giữa chừng qua `job_cancel`.
  - Kiểm chứng: TC-INT-UPD-003
- **AC-D03-06** (REQ-D03-09, REQ-D03-10) — Given lần lượt: chữ ký minisign sai, body bị sửa 1 byte, chữ ký bằng key id không nhúng, installer đúng minisign nhưng **không** Authenticode, URL ngoài `dl.<domain>`, manifest thiếu `signature`, kích thước > 2 × installer hiện hành, Then mỗi ca: không chạy installer, tệp tải bị xoá, log `warn`, mã IPC `E_UPDATE_SIGNATURE` kèm `params.reason` đúng, UI hiện lỗi i18n; Given chữ ký bằng pubkey **kế tiếp** (đang xoay khoá), Then hợp lệ.
  - Kiểm chứng: TC-INT-UPD-002, TC-UNIT-UPD-002, TC-UNIT-UPD-006
- **AC-D03-07** (REQ-D03-11) — Given mock trả 500, timeout 15 s, DNS lỗi, When kiểm tra tự động, Then không có thông báo UI, log `info`, app vẫn mở/chỉnh/xuất ảnh bình thường; kiểm tra thủ công trả `E_NETWORK_OFF` và hiện lỗi thân thiện.
  - Kiểm chứng: TC-INT-UPD-004
- **AC-D03-08** (REQ-D03-12, REQ-D03-13) — Given đang export 50 ảnh, When chọn "Cập nhật", Then nút đổi thành "Cài sau khi xong", installer chưa chạy; khi export xong và người dùng đã chọn tự cài, Then sidecar được flush (mtime + nội dung khớp trạng thái cuối), tiến trình con (`--thumb-decoder`, `--crash-monitor`) dừng, installer chạy `/P /UPDATE`, app khởi động lại ở phiên bản mới.
  - Kiểm chứng: TC-INT-UPD-011, TC-E2E-UPD-001
- **AC-D03-09** (REQ-D03-13, REQ-D03-14, REQ-D03-15) — E2E trên `windows-latest`: Given cài 0.0.1-test (D01 installer, khoá test, endpoint mock), preset người dùng + settings + sidecar mẫu, When mock phát 0.0.2-test và tự chấp nhận (feature `e2e`), Then sau ≤ 3 phút app báo 0.0.2, dữ liệu giữ nguyên (sha256), "Có gì mới" hiển thị đúng ghi chú; Given installer giả trả mã 1, Then 0.0.1 vẫn chạy và báo lỗi.
  - Kiểm chứng: TC-E2E-UPD-001, TC-E2E-UPD-002
- **AC-D03-10** (REQ-D03-16) — Given đang ở 1.1.0-beta.2 kênh beta, When đổi sang stable và stable mới nhất là 1.0.3, Then không đề nghị gì; When stable 1.1.0 phát hành, Then đề nghị 1.1.0; settings/preset/license không đổi.
  - Kiểm chứng: TC-UNIT-UPD-001, TC-INT-UPD-006
- **AC-D03-11** (REQ-D03-17) — Given đã cập nhật 0.0.1 → 0.0.2 qua updater (kho `updates/previous/` có installer đã ký 0.0.1), mạng ngắt, When chọn "Quay lại 0.0.1", Then cảnh báo sidecar hiện, installer chạy `/P /UPDATE /ROLLBACK`, app khởi động ở 0.0.1, dữ liệu còn, và 0.0.2 không được đề nghị lại cho tới khi có bản > 0.0.2; Given kho trống, Then mục rollback bị vô hiệu kèm giải thích.
  - Kiểm chứng: TC-E2E-UPD-003
- **AC-D03-12** (REQ-D03-18) — Given chạy portable và mock có bản mới, Then chỉ thông báo + liên kết, không có yêu cầu tải installer, mục rollback ẩn.
  - Kiểm chứng: TC-INT-UPD-012
- **AC-D03-13** (REQ-D03-19, REQ-D03-22) — Worker (Vitest + Miniflare): với `rollout_percent=10`, bucket 0–9 nhận 200, 10–99 nhận 204; `blocked_versions` chứa bản mới → 204 cho mọi bucket; client manifest không có trường nội bộ; `Cache-Control: public, max-age=60` và `Vary: X-Install-Bucket`; workflow `update-promote` với `rollout_percent=0` → sau ≤ 5 phút client (TTL giả) nhận 204, audit có bản ghi.
  - Kiểm chứng: TC-UNIT-UPD-007, TC-INT-UPD-013
- **AC-D03-14** (REQ-D03-21, REQ-D03-23) — Given dry-run tag RC, When `release.yml` chạy, Then `.sig` xác minh được bằng pubkey commit trên tệp đã ký Authenticode, `latest.json` hợp lệ schema, R2 có `v<version>/` + manifest kênh rollout đúng; khoá riêng không xuất hiện trong log/artefact (gitleaks).
  - Kiểm chứng: TC-INT-UPD-014
- **AC-D03-15** (REQ-D03-24) — Given `cargo run -p update-mock -- --scenario <name>`, When liệt kê kịch bản, Then mỗi kịch bản trong contract có ít nhất 1 test sử dụng (kiểm bằng script đối chiếu tên).
  - Kiểm chứng: TC-INT-UPD-015

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Ảnh hưởng tới khởi động | 0 yêu cầu trước 30 s; chênh thời gian khởi động ≤ 3 % | bench khởi động bật/tắt update | TC-INT-UPD-001 |
| Chi phí main thread khi kiểm tra | ≤ 2 ms | tracing span | TC-UNIT-UPD-004 |
| RAM thêm khi tải (stream ra đĩa) | ≤ 16 MB | đo RSS trong lúc tải 80 MB | TC-INT-UPD-003 |
| Thời gian kill switch có hiệu lực | ≤ 5 phút (cache 60 s + chu kỳ) | Worker test + TTL giả | TC-INT-UPD-013 |
| E2E cập nhật N-1 → N (CI) | ≤ 3 phút sau khi chấp nhận | E2E | TC-E2E-UPD-001 |
| Dung lượng kho rollback | ≤ 1 installer (≈ 80 MB), xoá khi lên phiên bản kế tiếp | kiểm thư mục | TC-E2E-UPD-003 |
| Dữ liệu gửi mỗi lần kiểm tra | URL + 1 header bucket; 0 định danh | mock ghi request | TC-UNIT-UPD-005 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới dưới `common.*` theo `locale.schema.json` của SPEC-F05 (vi trước, en cùng PR):
  - `common.update.{available_title,available_body,update_now,later,skip_version,install_on_exit,install_after_jobs,downloading,verifying,ready_restart,up_to_date,check_failed,verify_failed,needs_license_upgrade,portable_notice,whats_new_title,rollback_title,rollback_warning_sidecar,rollback_unavailable,uac_declined,unsigned_warning}` (cảnh báo bản `UNSIGNED` đặt tại `common.update.unsigned_warning` thay cho `update.release_notes.unsigned_warning` vì schema F05 chỉ cho phép chuỗi đơn trong `common.*`; đồng bộ lại với SPEC-D02 khi D02 duyệt).
  - Tiêu đề mục Cài đặt (SPEC-U09 `SettingsRegistry`, `order: 90`): `common.settings.section.updates`.
  - Control lá (đủ 4 trường `label`, `tooltip_short`, `tooltip_long`, `guide_anchor` — DEC-007): `common.settings.update_auto_check`, `common.settings.update_channel`, `common.settings.update_check_now`, `common.settings.update_rollback`.
- Mục sổ hướng dẫn (thêm vào tệp đã tồn tại `docs/05-ux/user-guide/{vi,en}/12-cau-hoi-thuong-gap.md`, cùng tên file và anchor vi/en theo DEC-102): `12-cau-hoi-thuong-gap#cap-nhat`, `12-cau-hoi-thuong-gap#kenh-beta`, `12-cau-hoi-thuong-gap#quay-lai-phien-ban`.
- Thông báo cập nhật **không modal**, không cướp focus khi đang kéo slider; nút mặc định là "Để sau". Văn phong: nói rõ "Ảnh và chỉnh sửa của bạn được giữ nguyên".
- Ngân sách bundle: mục Settings `Updates.svelte`, dialog "Có gì mới" và rollback nạp lười bằng `import()` (không tăng entry chunk 250 KB gzip của shell).
- A11y: thông báo dùng `role="status"`; dialog "Có gì mới"/rollback có focus trap, Esc đóng; tiến trình tải có `aria-valuenow`.

## 7. Dữ liệu & hợp đồng
- `contracts/update-manifest.schema.json` — `latest.json` (client) + bản ghi KV phía server (trường nội bộ).
- `contracts/update_types.rs` — API Rust module `update`, trạng thái, lỗi nội bộ + ánh xạ `ErrorCode` F04, cấu hình, `UpdateLocalState`, IPC payload (`u32`, không `u64` theo DEC-162).
- `contracts/update-endpoint.md` — URL, header, mã trạng thái, cache, bucket, hành vi Worker.
- `contracts/mock-server-scenarios.md` — kịch bản mock server + TC dùng.
- `contracts/ci/updater-steps.yml` — bước release (`.sig`, `latest.json`, upload, promote) + workflow `update-promote` + job E2E.
- IPC (SPEC-F04 — đăng ký `ipc::commands()`, `ipc::events()`, `REGISTERED_EVENT_NAMES`, `build.rs`, `capabilities/main.json` chỉ `allow-update-*`, không cấp `updater:default` cho webview; tăng minor `API_VERSION` + `gen-contracts`): `update_get_state`, `update_check{manual}`, `update_download`, `update_install{when: "now"|"after_jobs"|"on_exit"}`, `update_skip_version{version}`, `update_set_channel{channel}`, `update_rollback_info`, `update_rollback`; event `app://update-state` (≤ 16 KB); job `JobKind::Download` (`"download"`, SPEC-F04).
- Lỗi IPC: dùng tập `ErrorCode` đóng của SPEC-F04 (`E_UPDATE_SIGNATURE`, `E_NETWORK_OFF`, `E_PERMISSION`, `E_INVALID_STATE`, `E_CANCELLED`, `E_UNKNOWN`) kèm `params.reason`; chi tiết máy đọc được mang trong `UpdateFailure` của `app://update-state`.
- Settings trong `settings.json` v2 (`updates`, `x-owner: SPEC-D03`, `snake_case` theo `settings.schema.json`): `updates.auto_check` (mặc định `true`, 07_SEC §5), `updates.channel` (`stable`), `updates.skipped_versions[]`.
- Trạng thái cục bộ máy ở `AppPaths::data_local/updates/state.json` (không nằm trong `settings.json`, không gửi qua `settings_get`, loại khỏi chẩn đoán F06): `install_uuid`, `last_run_version`, `rolled_back_from`, `whats_new_notes`.
- Thư mục qua `AppPaths` (SPEC-D01): `AppPaths::data_local/updates/{pending,previous,state.json}` (bản cài: `%LOCALAPPDATA%\LiteRAW\updates\...`, được uninstaller D01 giữ lại ngoài allowlist dọn cache; portable: `.\data\updates\state.json`, không tải installer/rollback).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-D01 (installer `/P /UPDATE /ROLLBACK`, `AppPaths`, portable, artefact `installer-build`), SPEC-D02 (Authenticode trước `.sig`, allowlist nhà phát hành), SPEC-D05 (Worker route, KV, R2, hostname — DEC-141), SPEC-D04 (`max_major` qua trait `LicenseMajorLimit`, chung lịch CRL), SPEC-F04 (IPC/job/ErrorCode), SPEC-F05 (i18n/schema), SPEC-F06 (log đã che, `--crash-monitor`), SPEC-P13 (flush `SidecarWriter`, đọc sidecar schema cao hơn ở chế độ read-only), SPEC-U09 (`SettingsStore`, `SettingsRegistry`).
- Rủi ro: **mất khoá minisign** = không thể phát hành cập nhật cho người dùng hiện có → backup offline bắt buộc, 2 người giữ (06 §2); kiểm khôi phục khoá định kỳ.
- Rủi ro: `tauri-plugin-updater` chỉ nhận 1 `pubkey` — chọn pubkey theo key id trước khi dựng updater (plan §2.3); hành vi khởi động lại sau cài phải kiểm ở spike (T-D03-01).
- Rủi ro: per-machine cần UAC mỗi lần cập nhật — chấp nhận (DEC-126); người dùng từ chối → giữ bản cũ (REQ-D03-14).
- Rủi ro: rollback chạm dữ liệu ghi bởi bản mới (sidecar/SQLite) — P13 đọc schema cao hơn ở chế độ read-only; U02 cache SQLite có thể dựng lại (chấp nhận).
- Rủi ro: staged rollout theo bucket mà người dùng ít → mẫu nhỏ; quyết định nâng % dựa trên crash-free (chỉ người opt-in) + báo cáo beta.
- Rủi ro pháp lý: header `X-Install-Bucket` theo Luật 91/2025/QH15 (BLK-011) theo dõi ở `verification.md` §6 trước Beta/GA; nếu Legal yêu cầu bỏ, client ngừng gửi header mà không phá Worker (thiếu header = bucket 99).
- Crate bổ sung (qua `cargo deny check`): `tauri-plugin-updater` 2.x (MIT/Apache-2.0, BOM #12), `minisign-verify` (MIT, phụ thuộc trực tiếp/bắc cầu của plugin updater), `semver` (MIT/Apache-2.0, đã có trong `Cargo.lock`), `windows` feature `Win32_Security_WinTrust` (MIT/Apache-2.0, đã có theo DEC-176); mock server `tools/update-mock` (chỉ dev/test, không phát hành) tái dùng `tokio` + `hyper` đã có trong `Cargo.lock`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-D03-01 — **Quyết định (CHG-0108):** Giữ rollback cục bộ 1 phiên bản (REQ-D03-17, DEC-129) trong phạm vi v1.0 theo kết luận Gate G0 của PO (`01_CONCEPT_CLARITY.md` Q-19: đáp ứng NFR-067, lưu tối đa 1 installer ~80 MB) và SPEC-D01 đã duyệt (CHG-0100 giữ `/P /UPDATE /ROLLBACK`). Trong v1.0 chỉ giữ installer đã tải qua updater trong `updates/previous/`; hoãn tự động tải nền bản trước sau cài tay từ web sang v1.x (kho trống thì vô hiệu mục rollback kèm giải thích).
- [x] Q-D03-02 — **Quyết định (CHG-0108):** Chốt DEC-130 — v1.0 chỉ tải installer đầy đủ (`*-setup.exe`); hoãn delta update (`bsdiff`/`zstd`) và component pack sang sau v1. Cập nhật chữ nghĩa FR-189 thực hiện ở đợt đồng bộ tài liệu sau.
- [x] Q-D03-03 — **Quyết định (CHG-0108):** Chốt DEC-127 và DEC-141 — endpoint duy nhất là `https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}` với host lấy từ `config/<env>.toml` (`updates.literaw.example` khi chưa đóng BLK-003; `127.0.0.1:<port>` ở `config/test.toml`). `07_SECURITY_PRIVACY_ARCH.md` §4 đã khớp; các tài liệu devops cũ đồng bộ ở đợt sau.
- [x] Q-D03-04 — **Quyết định (CHG-0108):** Runtime thêm `tauri-plugin-updater` 2.x (BOM #12), `minisign-verify` (MIT, đồng bộ với plugin updater; khác quyết định `ed25519-dalek` của M02), `semver` (đã có trong `Cargo.lock`) và bật feature `Win32_Security_WinTrust` trên `windows` hiện có (DEC-176), kiểm bằng `cargo deny check` ở T-D03-07. Mock server `tools/update-mock` (chỉ dev/test) tái dùng `tokio` + `hyper` đã có trong `Cargo.lock` (không thêm `axum` hay `tiny_http`), kiểm soát cắt kết nối TCP theo % mà không tăng phụ thuộc mới.
- [x] Q-D03-05 — **Quyết định (CHG-0108):** Chốt DEC-128 cho thiết kế kỹ thuật v1.0 — chỉ gửi `X-Install-Bucket` ∈ `0..99` tính từ `install_uuid` cục bộ (lưu ở `updates/state.json`, không rời máy, không phơi qua IPC); Worker không log IP/bucket/User-Agent; `07_SECURITY_PRIVACY_ARCH.md` §6 đã khớp. Ghi nhận xác nhận văn bản của Legal theo Luật 91/2025/QH15 (BLK-011) làm cổng trước Beta/GA trong `verification.md` §6 (nếu Legal yêu cầu bỏ, client ngừng gửi header và Worker mặc định bucket 99 không phá tương thích).
- [x] Q-D03-06 — **Quyết định (CHG-0108):** Chốt `Cache-Control: public, max-age=60` và `Vary: X-Install-Bucket` theo DEC-127 và SPEC-D05 REQ-D05-05 để kill switch có hiệu lực ≤ 5 phút. Cập nhật `03_AUTO_UPDATE.md` (đang ghi 300) thực hiện ở đợt đồng bộ tài liệu sau.
