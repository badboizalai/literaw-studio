---
id: SPEC-D02
title: Ký mã Authenticode (Azure Trusted Signing / EV trên HSM) trong CI + job kiểm chữ ký
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: QA/Release Engineer (R) · Tech Lead (A) · PO (chi phí/pháp nhân)
refs:
  fr: []
  us: []
  nfr: [NFR-041, NFR-043]
  adr: [ADR-009]
  risk: [RISK-010]
  blk: [BLK-003, BLK-004]
  imp: [IMP-PKG-003, IMP-PKG-004]
---
# SPEC-D02 — Ký mã trong CI và job kiểm chữ ký

> Hiến chương Điều 12.3 (cập nhật/installer ký số; không thực thi mã chưa ký từ mạng). Thiết kế nguồn: `docs/09-devops/01_CI_CD.md` §4 (bước Azure Trusted Signing, thứ tự ký), `02_PACKAGING_WINDOWS.md` §7–8 (SmartScreen, các bước ký), `06_ENVIRONMENTS_SECRETS.md` (OIDC, environment `production`). Phụ thuộc SPEC-D01 (artefact + `bundle-manifest.json` cột `sign`). Quyết định mới: DEC-131; câu hỏi PO: Q-18.

## 1. Bối cảnh & mục tiêu
Installer chưa ký bị SmartScreen chặn bằng màn hình "Windows protected your PC" và nhiều AV phổ biến ở Việt Nam cô lập (RISK-010) — với photographer không rành kỹ thuật, đó là điểm rơi lớn nhất của phễu Beta. Ký Authenticode cho mọi binary **của chúng ta** (exe, uninstaller, DLL LibRaw/libz/jpeg62 tự build) và cho installer, có timestamp, giúp Windows nhận diện nhà phát hành và là lớp tin cậy thứ nhất; minisign của updater (SPEC-D03) là lớp thứ hai, độc lập. Spec này đưa việc ký vào `release.yml` mà **không có khoá ký dài hạn nào nằm trong repo hay runner**, và thêm một job kiểm chữ ký độc lập chặn phát hành nếu có bất kỳ tệp nào ký sai, thiếu timestamp hoặc sai nhà phát hành.

## 2. Phạm vi
- Trong phạm vi:
  - Một điểm vào ký duy nhất `tools/sign/sign.ps1` với hai provider: `azure-trusted-signing` (ưu tiên) và `keyvault-cert` (chứng chỉ OV/EV trên Azure Key Vault HSM, qua AzureSignTool); provider `none` cho dev/PR.
  - Tích hợp `bundle.windows.signCommand` của Tauri (exe, uninstaller, installer) + ký trước DLL "ours" trong bước stage (DEC-131).
  - Xác thực OIDC federated credential tới Azure; secret chỉ trong environment `production`, chỉ trên tag được bảo vệ.
  - Timestamp RFC 3161 SHA-256 bắt buộc, thử lại có backoff qua ≥ 2 TSA.
  - Job `verify-signatures` trên runner sạch: kiểm mọi PE trong installer, bản offline, portable; nhà phát hành khớp allowlist; báo cáo `signing-report.json`; chặn `publish`.
  - Kiểm sức khoẻ ký hằng tuần (đăng nhập + ký thử; hạn chứng chỉ OV/EV).
  - Artefact kiểm thử có thể chưa ký. Đề xuất beta kín theo REQ-D02-10 đang bị chặn (xem §9–10).
  - Quy trình kiểm SmartScreen/Defender/AV thủ công mỗi RC.
- **Ngoài phạm vi (Out of scope):**
  - Minisign/khoá updater, `latest.json`, xác minh chữ ký phía client (SPEC-D03) — D02 chỉ bảo đảm `.sig` được tính **sau** Authenticode và job verify kiểm thứ tự đó.
  - Đăng ký tài khoản Azure Trusted Signing/mua chứng chỉ, xác minh danh tính pháp nhân (việc người — PO/Release Engineer; theo dõi ở BLK-004).
  - Ký license ed25519 (SPEC-D04); upload PDB/symbol (SPEC-D06); SBOM/attestation chuỗi cung ứng (SPEC-D07).
  - Ký model AI (SPEC-M02 — sha256 + registry); ký MSIX/Store.
  - Runner self-hosted với USB token (loại — xem plan §2.4).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D02-01 | Event | WHEN `release.yml` chạy cho tag `v*` trong environment `production`, hệ thống SHALL ký Authenticode (digest SHA-256, timestamp RFC 3161 SHA-256) mọi tệp có `sign: "ours"` trong `bundle-manifest.json` **trước** khi đóng gói NSIS, rồi ký `literaw-studio.exe`, `uninstall.exe` và cuối cùng `*-setup.exe`/`*-offline-setup.exe` qua `signCommand` (DEC-131). | NFR-041, 01_CI_CD §4, DEC-131 |
| REQ-D02-02 | Ubiquitous | Mọi thao tác ký SHALL đi qua `tools/sign/sign.ps1 -File <path>` với provider chọn bằng biến repo `SIGNING_PROVIDER` ∈ {`azure-trusted-signing`, `keyvault-cert`, `none`}; không bước CI nào khác được gọi `signtool sign` trực tiếp. | 02_PACKAGING §8 |
| REQ-D02-03 | Ubiquitous | Xác thực tới dịch vụ ký SHALL dùng OIDC federated credential (`id-token: write`) gắn với repo + environment `production` + tag `refs/tags/v*`; repo và workflow SHALL NOT chứa client secret, PFX hay mật khẩu chứng chỉ. | 06_ENVIRONMENTS_SECRETS §3, NFR-043 |
| REQ-D02-04 | Unwanted | IF workflow chạy từ PR, fork, nhánh không phải tag `v*` hoặc lịch nightly THEN bước ký SHALL không chạy, provider SHALL là `none`, và tên artefact SHALL có hậu tố `-unsigned`. | 06_ENVIRONMENTS_SECRETS §3 |
| REQ-D02-05 | Unwanted | IF máy chủ timestamp lỗi hoặc quá thời gian THEN `sign.ps1` SHALL thử lại tối đa 3 lần/TSA với backoff 2–4–8 s qua ít nhất 2 TSA trong `contracts/signing-policy.json`; IF vẫn lỗi THEN job SHALL fail (không bao giờ phát hành tệp ký mà không có timestamp). | NFR-041 |
| REQ-D02-06 | Ubiquitous | Tệp `sign: "vendor-signed"` (CRT MSVC, ONNX Runtime, DirectML) SHALL NOT bị ký lại; job verify SHALL xác nhận chữ ký gốc `Valid` và nhà phát hành thuộc allowlist vendor (Microsoft Corporation). | Constitution 8.1, DEC-131 |
| REQ-D02-07 | Event | WHEN job `build` hoàn tất, job `verify-signatures` (runner `windows-latest` mới, không có secret) SHALL tải artefact và kiểm: `signtool verify /pa /tw` + `Get-AuthenticodeSignature` = `Valid` cho installer, bản offline và **mọi** tệp PE trong payload + portable; subject/thumbprint khớp `signing-policy.json`; digest SHA-256; có timestamp; binary trong portable trùng sha256 với payload installer; rồi ghi `dist/signing-report.json`. | NFR-041, IMP-PKG-003 |
| REQ-D02-08 | Unwanted | IF bất kỳ kiểm tra nào của `verify-signatures` thất bại THEN job `publish` (upload R2, GitHub Release, cập nhật manifest — SPEC-D03) SHALL không chạy. | IMP-PKG-004 |
| REQ-D02-09 | Event | WHEN `verify-signatures` chạy, hệ thống SHALL kiểm `*-setup.exe.sig` xác minh được bằng `minisign -V` với pubkey của kênh trên **chính tệp đã ký Authenticode** (bảo đảm `.sig` được tính sau cùng). | 01_CI_CD §4 (thứ tự ký) |
| REQ-D02-10 | Optional | WHERE `SIGNING_PROVIDER = none`, hệ thống SHALL chặn phát hành. **Ngoại lệ bị chặn (§9–10).** Quyết định được giao dành ngoại lệ `UNSIGNED` cho beta kín (`-beta.N`) với nhãn trong tên tệp và release notes, `SHA256SUMS.txt` và hướng dẫn SmartScreen. Mọi bản công khai, kể cả beta/RC, SHALL có chữ ký. | BLK-004, NFR-041, Hiến chương Điều 12.3 |
| REQ-D02-11 | Event | WHEN lịch hằng tuần (thứ Hai 02:00 UTC) chạy `signing-health`, hệ thống SHALL đăng nhập OIDC, ký thử một tệp mẫu rồi verify; với provider `keyvault-cert` SHALL cảnh báo (mở issue `area:release`) khi chứng chỉ còn ≤ 45 ngày; lỗi bất kỳ SHALL mở issue. | NFR-041 |
| REQ-D02-12 | Ubiquitous | `signing-report.json` (theo `contracts/signing-report.schema.json`) SHALL được lưu cùng release ≥ 12 tháng, gồm: tệp, sha256 trước/sau ký, provider, subject + thumbprint, thời điểm timestamp (UTC), TSA, run id, commit SHA. | 06_ENVIRONMENTS_SECRETS §3 (kiểm toán) |
| REQ-D02-13 | Event | WHEN một RC/beta được tạo, QA SHALL tải installer qua trình duyệt (có Mark-of-the-Web) trên VM Win11 sạch và ghi kết quả SmartScreen, Defender và ≥ 3 AV phổ biến VN (Kaspersky, BKAV, Avast) vào `verification.md`; phát hiện nhầm SHALL được nộp mẫu cho nhà cung cấp trước khi phát hành stable. | RISK-010, 08_QA_CHECKLISTS §3.4 |
| REQ-D02-14 | Ubiquitous | Thông tin nhà phát hành hiển thị (subject CN/O) SHALL trùng `bundle.publisher` của installer (SPEC-D01) và tên pháp nhân đã chốt (BLK-003); job verify SHALL fail nếu khác. | BLK-003, REQ-D01-20 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D02-01** (REQ-D02-01, REQ-D02-02, REQ-D02-06) — Given tag `v0.9.0-rc.1` với provider thật, When `release.yml` chạy, Then `literaw-studio.exe`, `uninstall.exe`, `libraw.dll`, `libz.dll`, `jpeg62.dll`, `*-setup.exe`, `*-offline-setup.exe` có chữ ký LiteRAW hợp lệ + timestamp; `vcruntime140.dll`, `onnxruntime.dll`, `DirectML.dll` giữ chữ ký Microsoft gốc (thumbprint không đổi so với nguồn); log CI không có lời gọi `signtool sign` ngoài `sign.ps1` (grep workflow).
  - Kiểm chứng: TC-INT-SIGN-001, TC-INT-SIGN-002
- **AC-D02-02** (REQ-D02-03, REQ-D02-04) — Given PR từ fork và lịch nightly, When workflow chạy, Then không có bước ký nào chạy, artefact mang hậu tố `-unsigned`, và `gitleaks` + kiểm workflow không thấy secret/PFX; Given nhánh `main` (không tag) gọi `workflow_dispatch`, Then đăng nhập OIDC bị Azure từ chối (subject claim không khớp) và job dừng an toàn.
  - Kiểm chứng: TC-INT-SIGN-003
- **AC-D02-03** (REQ-D02-05) — Given TSA thứ nhất trả 503 (giả lập bằng URL lỗi trong cấu hình test) và TSA thứ hai bình thường, When ký, Then tệp có timestamp từ TSA thứ hai và log ghi 3 lần thử; Given mọi TSA lỗi, Then `sign.ps1` thoát khác 0 và job fail.
  - Kiểm chứng: TC-UNIT-SIGN-001
- **AC-D02-04** (REQ-D02-07, REQ-D02-08) — Given artefact mà một DLL "ours" (vd. `jpeg62.dll`) bị bỏ sót khi ký, When `verify-signatures` chạy, Then job fail, báo tên tệp + trạng thái `NotSigned`, và job `publish` bị skip; Given DLL vendor thiếu chữ ký gốc hoặc portable chứa exe khác sha256 so với payload installer, Then fail và không ký lại DLL vendor.
  - Kiểm chứng: TC-INT-SIGN-004
- **AC-D02-05** (REQ-D02-07, REQ-D02-14) — Given tệp ký bằng chứng chỉ test tự cấp (subject khác allowlist), When verify, Then fail với `SIGNER_NOT_ALLOWED`; Given subject khớp nhưng `bundle.publisher` khác, Then fail với `PUBLISHER_MISMATCH`.
  - Kiểm chứng: TC-INT-SIGN-004
- **AC-D02-06** (REQ-D02-09) — Given `.sig` được tính trên installer **trước** khi ký Authenticode, When verify, Then `minisign -V` thất bại và job fail với `SIG_ORDER`.
  - Kiểm chứng: TC-INT-SIGN-005
- **AC-D02-07** (REQ-D02-10) — Given `SIGNING_PROVIDER=none`, When chạy pipeline phát hành stable, RC hoặc beta, Then chặn publish. Ca beta kín `UNSIGNED` chờ giải quyết §9–10.
  - Kiểm chứng: TC-INT-SIGN-006
- **AC-D02-08** (REQ-D02-11) — Given workflow `signing-health` với provider giả lập chứng chỉ còn 30 ngày, When chạy, Then mở issue nhãn `area:installer`/`release` với hạn; Given OIDC lỗi, Then mở issue và job đỏ.
  - Kiểm chứng: TC-INT-SIGN-007
- **AC-D02-09** (REQ-D02-12) — Given release RC, When tải `signing-report.json` từ artefact, Then hợp lệ theo `contracts/signing-report.schema.json`, liệt kê đúng mọi tệp PE trong manifest với sha256 trước/sau và thời điểm timestamp.
  - Kiểm chứng: TC-UNIT-SIGN-002
- **AC-D02-10** (REQ-D02-13) — Given RC đã ký, When QA tải qua Edge trên VM Win11 sạch và chạy, Then kết quả SmartScreen/Defender/AV được ghi vào `verification.md` §2 kèm ảnh chụp; Properties → Digital Signatures hiển thị tên pháp nhân và timestamp.
  - Kiểm chứng: TC-E2E-SIGN-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian ký thêm vào job build | ≤ 5 phút (≈ 10 tệp, kể cả retry TSA bình thường) | Actions timing | TC-INT-SIGN-001 |
| Thời gian job `verify-signatures` | ≤ 6 phút | Actions timing | TC-INT-SIGN-004 |
| Tỉ lệ tệp PE "ours" có chữ ký + timestamp | 100 % | `signing-report.json` | TC-INT-SIGN-004 |
| Secret ký dài hạn trong repo/runner | 0 | gitleaks + review | TC-INT-SIGN-003 |
| Chi phí dịch vụ ký | ≤ ngân sách PO duyệt (Q-18) | hoá đơn | — |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Không có UI trong app. Chuỗi người dùng duy nhất: mục sổ tay `12-cau-hoi-thuong-gap#smartscreen` (vi/en) — giải thích chữ ký, cách kiểm Properties → Digital Signatures, hướng dẫn "More info → Run anyway" chỉ trong ca kiểm thử nội bộ; hướng dẫn phát hành beta kín `UNSIGNED` chờ §10, và cách đối chiếu SHA256.
- Release notes (SPEC-D03 `notes`/`notes_en`) của bản `UNSIGNED` SHALL có câu cảnh báo chuẩn (key `common.update.unsigned_warning`, dùng chung khi D03 hiển thị).
- Không key tooltip mới.

## 7. Dữ liệu & hợp đồng
- `contracts/signing-policy.json` — provider, allowlist subject/thumbprint (ours + vendor), danh sách TSA, lớp tệp (ours/vendor), chính sách tag.
- `contracts/sign-cli.md` — giao diện `tools/sign/sign.ps1` (tham số, biến môi trường, mã thoát) và `tools/sign/verify.ps1`.
- `contracts/signing-report.schema.json` — báo cáo kiểm toán.
- `contracts/ci/sign-steps.yml` — các bước chèn vào job `build` của `release.yml` (SPEC-D01).
- `contracts/ci/verify-signatures.yml` — job verify + `signing-health` (lịch tuần).
- Cấu hình Tauri: `bundle.windows.signCommand = "pwsh -NoProfile -File tools/sign/sign.ps1 -File %1"` (chỉ trong `tauri.release.conf.json`).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-D01 (artefact, manifest `sign`), SPEC-D03 (`.sig` sau ký), BLK-004 (chứng chỉ/tài khoản), BLK-003 (tên pháp nhân hiển thị), SPEC-F00 (environment `production`, tag protection).
- Rủi ro: Azure Trusted Signing có điều kiện đăng ký theo quốc gia/loại pháp nhân và lịch sử hoạt động — có thể không cấp cho pháp nhân Việt Nam (01_CI_CD §4 ghi "cần xác minh"); phương án B là chứng chỉ OV/EV trên Key Vault HSM (Q-18). Tên dịch vụ/endpoint/action có thể đã đổi — kiểm lại khi implement.
- Rủi ro: chứng chỉ Azure Trusted Signing có hiệu lực rất ngắn (ngày) → **thiếu timestamp = chữ ký hết hạn gần như ngay** → REQ-D02-05 bắt buộc.
- Rủi ro: SmartScreen vẫn cảnh báo ở các bản đầu dù đã ký (uy tín tích luỹ) — RISK-010; giữ tên tệp/nhà phát hành ổn định, nộp mẫu.
- Rủi ro: ký trong `signCommand` làm hash binary thay đổi → `check-bundle` (D01) so sha256 phải chạy với sha256 **sau ký**; D01 `check-bundle` dùng sha256 đọc từ payload, không từ `target/` trước ký.

## 9. Câu hỏi mở

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02 (CHG-0113, DEC-180).

- [x] Q-D02-01 — Chọn qua `SIGNING_PROVIDER`: ưu tiên Azure Trusted Signing, phương án thay thế là chứng chỉ OV/EV trên Azure Key Vault HSM.
- [x] Q-D02-02 — Quyết định được giao cho phép beta kín `UNSIGNED` theo REQ-D02-10 và yêu cầu ký mọi bản công khai. Phần beta kín xung đột với Hiến chương Điều 12.3 và NFR-041 (installer phải ký). **SPEC-D02 giữ Draft**. REQ-D02-10 bị chặn cho đến khi có ngoại lệ hiến chương có hạn và xử lý NFR-041, hoặc có quyết định thay thế.
- [x] Q-D02-03 — Thiếu chữ ký gốc trên DLL vendor thì fail verify. Giữ REQ-D02-06.
- [x] Q-D02-04 — Đồng bộ 01_CI_CD §4 với toolchain ghim trong `rust-toolchain.toml` và xác thực Azure OIDC theo REQ-F00-02, REQ-D02-03.

## 10. Cổng trước phát hành

Sau khi spec được duyệt, có thể viết mã và kiểm bằng fixture. Chưa đóng cổng tương ứng thì chưa phát hành hay triển khai.

| Cổng mở | Chủ trì | Chặn |
|---|---|---|
| BLK-003 — pháp nhân, publisher và tên miền thật | PO | Beta có ký, mọi bản công khai và triển khai endpoint thật |
| BLK-004 — tài khoản Azure, xác minh danh tính, profile/chứng chỉ HSM và cấu hình OIDC | QA/Release Engineer + PO | Beta có ký, mọi bản công khai và triển khai dịch vụ ký |
| Q-D02-02 — xử lý xung đột Hiến chương Điều 12.3 / NFR-041 | Chủ dự án + Tech Lead | Beta kín `UNSIGNED` |
