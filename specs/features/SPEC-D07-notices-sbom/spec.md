---
id: SPEC-D07
title: Thông báo bên thứ ba (THIRD_PARTY_NOTICES) sinh tự động + SBOM CycloneDX cho mỗi bản phát hành
status: Draft
version: 0.1
owner: QA/Release Engineer (A/R) · Tech Lead (C) · Legal (C — nội dung nghĩa vụ license) · Frontend (R — màn hình Giấy phép)
refs:
  fr: [FR-187]
  us: []
  nfr: [NFR-043, NFR-045, NFR-041, NFR-057]
  adr: [ADR-004, ADR-009, ADR-011]
  risk: [RISK-004, RISK-012]
  blk: [BLK-005]
  imp: [IMP-SEC-004, IMP-PKG-002]
---
# SPEC-D07 — Third-party notices + SBOM (CycloneDX)

> Hiến chương Điều 8.1 (mọi dependency có license thương mại), 8.2 (LGPL chỉ liên kết động + thông báo), 8.3 (model AI), **8.4 (THIRD_PARTY_NOTICES sinh tự động, kèm installer)**. Chuẩn: STD-B13 CycloneDX 1.6 (ECMA-424), STD-B12 SPDX; checklist CHK-SEC-SBOM, CHK-LEG-LIC (`12-concepts-standards/03_COMPLIANCE_CHECKLIST.md` 2.5–2.6). Nguồn: `11-legal/01_THIRD_PARTY_LICENSES.md` §4–5, `09-devops/02_PACKAGING_WINDOWS.md`, `04-architecture/07_SECURITY_PRIVACY_ARCH.md` §7, `SPEC-F01 license-obligations.md`, `models/models.lock.json` (DEC-001). Quyết định: DEC-149.

## 1. Bối cảnh & mục tiêu
Bản cài LiteRAW đóng gói hàng trăm crate Rust, gói npm trong webview, DLL C/C++ (LibRaw LGPL/CDDL, ONNX Runtime, DirectML, libjpeg-turbo, zlib), dữ liệu (lensfun DB CC-BY-SA, font OFL, LUT/preset) và model AI. Phân phối thương mại đòi hỏi: (1) **thông báo bản quyền + văn bản license** đầy đủ kèm installer và xem được trong app; (2) **nghĩa vụ LGPL** cho LibRaw (nguồn, cách thay DLL — ADR-004, DEC-002); (3) **SBOM CycloneDX** đính kèm mỗi release để khách doanh nghiệp/QA kiểm chuỗi cung ứng. Spec này biến các việc đó thành **một công cụ + một job CI** chạy tất định, fail khi thiếu license hoặc có thành phần không khai báo. Người hưởng lợi: Legal, QA/Release, khách studio/doanh nghiệp, cộng đồng OSS.

## 2. Phạm vi
- Trong phạm vi:
  - Công cụ `tools/notices` (Rust bin) — gộp nguồn, kiểm chính sách, sinh notices (HTML/TXT/JSON/MD) và SBOM CycloneDX 1.6 JSON (DEC-149).
  - Nguồn: `cargo-cyclonedx` + `cargo-about` (Rust), `@cyclonedx/cyclonedx-npm` + trường license từ lockfile pnpm (UI), `third_party/THIRD_PARTY.toml` khai báo tay (DLL/dữ liệu/font/LUT/redistributable), `models/models.lock.json` (model AI, 3 lớp license).
  - Kiểm độ phủ: mọi tệp trong thư mục bundle NSIS/portable phải thuộc một component hoặc danh sách tệp first-party.
  - Đầu ra installer: `licenses/THIRD_PARTY_NOTICES.html`, `.txt`, `notices.json`, văn bản license đầy đủ (`licenses/texts/<SPDX>.txt`), `licenses/LibRaw/` (LGPL-2.1/CDDL, offer nguồn, hướng dẫn thay `libraw.dll`).
  - Repo: `THIRD_PARTY_NOTICES.md` ở gốc sinh tự động + CI kiểm không lệch.
  - SBOM `literaw-studio-<ver>-windows-x64.cdx.json` đính GitHub Release + R2 + `SHA256SUMS.txt`; job SBOM trong `release.yml`, chạy thử (không upload) trong `nightly.yml` và PR đổi lockfile.
  - Màn hình "Trợ giúp → Giấy phép mã nguồn mở" (đọc `notices.json` cục bộ, tìm kiếm, xem văn bản license).
- **Ngoài phạm vi (Out of scope):**
  - Chính sách allow/deny license cho crate (`deny.toml` — SPEC-F00) và license gate model (SPEC-F00 `license-models`, SPEC-M02) — D07 **tái dùng** kết quả, không định nghĩa lại.
  - Header `SPDX-License-Identifier` trong mọi tệp mã / REUSE lint (CHK-LEG-LIC — theo dõi ở F00).
  - SLSA provenance, Scorecard (CHK-SEC-SLSA), ký SBOM (v1.1 cân nhắc ký bằng khóa updater riêng).
  - Quét lỗ hổng như gate phát hành (NFR-043 dùng `cargo audit`/`cargo deny` ở F00); D07 chỉ chạy `osv-scanner` báo cáo trên SBOM (tùy chọn).
  - Hoàn thiện nội dung pháp lý (Legal xác nhận LGPL vs CDDL cho LibRaw — `11-legal/01` §6).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D07-01 | Ubiquitous | `tools/notices` SHALL nhận 4 nguồn (Cargo, npm, `THIRD_PARTY.toml`, `models.lock.json`) và sinh **một** danh sách component chuẩn hóa `{name, version, purl?, kind, licenses (SPDX expression), copyright, source_url, hashes?, shipped_files[], obligations[]}`; component trùng (cùng purl) SHALL được gộp. | DEC-149, 11-legal/01 §5 |
| REQ-D07-02 | Ubiquitous | Mỗi component được phân phối SHALL có biểu thức license SPDX hợp lệ và văn bản license tương ứng; component chỉ dùng lúc build/dev (dev-dependency, build-tool, test) SHALL bị loại khỏi notices nhưng vẫn ghi trong SBOM với `scope: excluded`. | Constitution 8.1, 8.4 |
| REQ-D07-03 | Unwanted | IF một component phân phối thiếu license, có license không thuộc allowlist hợp nhất (deny.toml + npm allowlist + `THIRD_PARTY.toml.policy`), có `NOASSERTION`, hoặc model không qua gate 3 lớp THEN `tools/notices check` SHALL fail với danh sách component và lý do. | Constitution 8.1–8.3, NFR-045 |
| REQ-D07-04 | Ubiquitous | Mục `THIRD_PARTY.toml` SHALL có `name`, `version`, `spdx`, `source_url`, `files` (glob trong bundle), `sha256` cho từng tệp nhị phân phân phối, `obligations` (enum), `approved_by`, `approved_on`; mục LGPL SHALL có `linking = "dynamic"` và `source_offer`. | contracts/third-party.schema.json, ADR-004 |
| REQ-D07-05 | Event | WHEN `tools/notices coverage --bundle <dir>` chạy trên thư mục bundle NSIS hoặc portable, hệ thống SHALL ánh xạ mọi tệp tới đúng một component hoặc mục first-party (`first_party.toml`) và SHALL fail nếu còn tệp không ánh xạ hoặc hash DLL/model khác `sha256` khai báo. | IMP-PKG-002, CHK-SEC-SBOM |
| REQ-D07-06 | Ubiquitous | Notices SHALL gồm: tên + phiên bản + license + copyright mỗi component; văn bản đầy đủ mỗi license SPDX xuất hiện (một lần); mục riêng LibRaw (lựa chọn LGPL-2.1 hoặc CDDL-1.0 theo ADR-004/ADR-011, offer nguồn đúng tag, hướng dẫn thay `libraw.dll`); ghi công lensfun DB (CC-BY-SA, tách thư mục — DEC-057); model AI với 3 license code/weights/dataset + attribution (M02 REQ-M02-21). | Constitution 8.2, 8.4, DEC-002 |
| REQ-D07-07 | Ubiquitous | Đầu ra SHALL tất định: cùng lockfile + cùng `THIRD_PARTY.toml` + `SOURCE_DATE_EPOCH` → byte giống nhau (sắp xếp theo purl/tên, `serialNumber` = UUIDv5(namespace dự án, version), `metadata.timestamp` từ `SOURCE_DATE_EPOCH`). | DEC-149 |
| REQ-D07-08 | Event | WHEN một PR thay đổi `Cargo.lock`, `pnpm-lock.yaml`, `third_party/THIRD_PARTY.toml` hoặc `models/models.lock.json`, CI SHALL chạy `tools/notices check` + sinh `THIRD_PARTY_NOTICES.md` và fail nếu tệp ở gốc repo lệch bản sinh (`git diff --exit-code`). | DEC-149, NFR-043 |
| REQ-D07-09 | Ubiquitous | SBOM SHALL theo CycloneDX 1.6 JSON, hợp lệ với schema chính thức (vendored, ghim hash), có `metadata.component` = LiteRAW Studio (version, purl `pkg:generic/literaw-studio@<ver>`), `components[]` gồm crate/npm/DLL/data/font/model (model dùng `type: machine-learning-model`, dataset tham chiếu trong `data`/`properties`), `dependencies[]` cho Rust và npm, `hashes` SHA-256 cho mọi tệp nhị phân phân phối. | STD-B13, CHK-SEC-SBOM |
| REQ-D07-10 | Event | WHEN workflow `release.yml` chạy cho tag `v*.*.*`, job `sbom` SHALL chạy sau build và trước ký/publish, sinh SBOM + notices từ đúng bundle đã build, chạy `coverage` + validate schema, đặt notices vào `licenses/` của installer trước khi đóng gói NSIS, và đính SBOM + `.sha256` vào release; lỗi bất kỳ SHALL chặn publish. | 01_CI_CD §4, 07_SEC §7, NFR-041 |
| REQ-D07-11 | Event | WHEN người dùng mở "Trợ giúp → Giấy phép mã nguồn mở", UI SHALL đọc `licenses/notices.json` cục bộ (không mạng), hiển thị danh sách nhóm theo loại (thư viện, DLL, dữ liệu, font, model AI) có ô tìm kiếm (không dấu), và mở văn bản license đầy đủ khi chọn; trang SHALL tải ≤ 500 ms với ≤ 2 000 component. | Constitution 8.4, 11-legal/01 §5 |
| REQ-D07-12 | Ubiquitous | Mọi chuỗi giao diện của màn hình Giấy phép SHALL dùng key i18n vi/en; nội dung license (văn bản pháp lý gốc) SHALL hiển thị nguyên văn tiếng Anh/ngôn ngữ gốc, kèm một câu giải thích tiếng Việt cho mục LibRaw/LGPL. | Constitution 5.1, NFR-057 |
| REQ-D07-13 | Optional | WHERE job `nightly.yml` chạy, hệ thống SHALL sinh SBOM từ `main` (không upload), chạy `osv-scanner --sbom` và đăng báo cáo lỗ hổng (không chặn) dưới dạng artefact + tóm tắt. | 07_SEC §7 |
| REQ-D07-14 | Ubiquitous | SBOM và notices SHALL không chứa đường dẫn tuyệt đối của máy build, tên người dùng runner, biến môi trường hay secret; đường dẫn tệp trong SBOM SHALL tương đối với gốc bundle. | Constitution 1.4, 06_ENV §3 |
| REQ-D07-15 | Unwanted | IF gói npm production của `ui/` (từ `pnpm-lock.yaml`) có license thiếu/`UNLICENSED`/ngoài npm allowlist THEN `tools/notices check` SHALL fail (kiểm license npm do D07 sở hữu bằng công cụ dev-only đọc lockfile, không thêm vào bản phân phối; F00 chỉ giữ `pnpm audit` + `cargo deny` — Q7 F00). | Constitution 8.1, F00 Q7 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D07-01** (REQ-D07-01, -02) — Given fixture workspace nhỏ (3 crate, 2 gói npm, 1 DLL, 1 font, 1 model), When `tools/notices generate`, Then danh sách có đúng 7 component phân phối, dev-dependency nằm trong SBOM với `scope: excluded` và vắng khỏi notices; purl trùng được gộp.
  - Kiểm chứng: TC-UNIT-SBOM-001
- **AC-D07-02** (REQ-D07-03) — Given fixture có crate `GPL-3.0-only`, gói npm `UNLICENSED`, mục TOML thiếu `spdx`, model weights `CC-BY-NC-4.0`, When `check`, Then exit ≠ 0 và báo đúng 4 lỗi với tên + lý do; bỏ từng lỗi → hết lỗi tương ứng.
  - Kiểm chứng: TC-UNIT-SBOM-002
- **AC-D07-03** (REQ-D07-04) — Given `third_party/THIRD_PARTY.toml`, When validate theo `contracts/third-party.schema.json`, Then hợp lệ; mục LibRaw có `linking = "dynamic"`, `source_offer`, `sha256` cho `libraw.dll`; xóa `approved_by` → lỗi.
  - Kiểm chứng: TC-UNIT-SBOM-003
- **AC-D07-04** (REQ-D07-05) — Given bundle NSIS thật từ `windows-latest`, When `coverage`, Then 100% tệp được ánh xạ; thêm `extra.dll` không khai báo hoặc sửa 1 byte `onnxruntime.dll` → fail nêu đúng tệp.
  - Kiểm chứng: TC-INT-SBOM-001
- **AC-D07-05** (REQ-D07-06) — Given notices sinh cho bản release, When đọc `THIRD_PARTY_NOTICES.txt`, Then có văn bản đầy đủ mọi SPDX id xuất hiện (mỗi cái 1 lần), mục LibRaw có offer nguồn với tag đúng phiên bản ghim + hướng dẫn thay DLL, ghi công lensfun, mỗi model ship có 3 license; Legal duyệt checklist.
  - Kiểm chứng: TC-INT-SBOM-002
- **AC-D07-06** (REQ-D07-07, -14) — Given cùng commit, When chạy 2 lần trên 2 runner khác nhau (ubuntu, windows) với cùng `SOURCE_DATE_EPOCH`, Then SBOM/notices giống byte (so sha256); grep đường dẫn tuyệt đối (`[A-Z]:\\`, `/home/`, `/Users/`, `runneradmin`) = 0.
  - Kiểm chứng: TC-INT-SBOM-003
- **AC-D07-07** (REQ-D07-08) — Given PR nâng 1 crate trong `Cargo.lock` mà không cập nhật `THIRD_PARTY_NOTICES.md`, When CI, Then job `notices` fail với diff; chạy `cargo run -p notices -- generate` rồi commit → xanh.
  - Kiểm chứng: TC-INT-SBOM-004
- **AC-D07-08** (REQ-D07-09) — Given SBOM release, When validate bằng schema CycloneDX 1.6 vendored, Then hợp lệ; có `metadata.component`, mọi DLL/model có SHA-256 khớp tệp trong bundle, model có `type: machine-learning-model`, `dependencies` không rỗng cho Rust/npm.
  - Kiểm chứng: TC-INT-SBOM-005
- **AC-D07-09** (REQ-D07-10) — Given tag thử `v0.9.0-rc.1` trên nhánh thử release, When `release.yml` chạy, Then installer chứa `licenses/THIRD_PARTY_NOTICES.html|txt`, `notices.json`, `texts/`, `LibRaw/`; release nháp có `*.cdx.json` + `.sha256`; cố ý làm `coverage` fail → không có bước publish nào chạy.
  - Kiểm chứng: TC-INT-SBOM-006
- **AC-D07-10** (REQ-D07-11, -12) — Given app đã cài, mạng chặn, When mở Trợ giúp → Giấy phép, tìm "libraw" và "lien ket" (không dấu), Then kết quả đúng, văn bản LGPL-2.1 mở được, tải ≤ 500 ms (Tier B, 2 000 component giả lập), chuỗi UI vi/en đủ key.
  - Kiểm chứng: TC-E2E-SBOM-001, TC-PERF-SBOM-001
- **AC-D07-11** (REQ-D07-13) — Given nightly, Then artefact `osv-report.json` + tóm tắt số lỗ hổng theo mức; job không fail khi có lỗ hổng (gate thuộc `cargo audit`/`deny`).
  - Kiểm chứng: TC-INT-SBOM-007
- **AC-D07-12** (REQ-D07-15) — Given fixture `pnpm-lock.yaml` có gói MIT, gói `UNLICENSED` và gói GPL-3.0, When `tools/notices check`, Then exit ≠ 0 và báo đúng 2 gói vi phạm với tên + license; bỏ chúng → exit 0; công cụ không có trong bundle phân phối.
  - Kiểm chứng: TC-UNIT-SBOM-008 (đề xuất)

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Job `sbom` trong release | ≤ 4 phút (không tính build) | thời gian CI | TC-PERF-SBOM-002 |
| Job `notices` trên PR | ≤ 2 phút (cache cargo) | thời gian CI | TC-PERF-SBOM-002 |
| Kích thước thêm vào installer (`licenses/`) | ≤ 3 MB (NFR-021 ≤ 150 MB tổng) | đo artefact | TC-PERF-SBOM-002 |
| Mở màn hình Giấy phép | ≤ 500 ms, ≤ 2 000 component | E2E timing | TC-PERF-SBOM-001 |
| RAM/VRAM app | không đổi khi không mở màn hình; ≤ 10 MB khi mở | đo | TC-PERF-SBOM-001 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới: `common.licenses.{title,search_placeholder,group_library,group_dll,group_data,group_font,group_model,version,license,copyright,source,view_text,libraw_note,model_note,empty}`; tool-leaf đủ 4 trường: `common.help.open_source_licenses`.
- Mục sổ hướng dẫn: `00-gioi-thieu#giay-phep-ma-nguon-mo`, `12-cau-hoi-thuong-gap#thay-thu-vien-libraw` (vi + en cùng anchor).
- Văn bản license gốc không dịch (giá trị pháp lý); `libraw_note` giải thích quyền thay DLL bằng tiếng Việt dễ hiểu.
- A11y: danh sách điều hướng bằng phím mũi tên, ô tìm kiếm có nhãn, văn bản license trong vùng cuộn có tiêu đề, tương phản AA.

## 7. Dữ liệu & hợp đồng
- `contracts/third-party.schema.json` — schema `third_party/THIRD_PARTY.toml` (đọc dưới dạng JSON tương đương).
- `contracts/THIRD_PARTY.example.toml` — mẫu mục LibRaw, ONNX Runtime, DirectML, libjpeg-turbo, lensfun DB, font.
- `contracts/notices.schema.json` — `licenses/notices.json` (UI đọc).
- `contracts/sbom-profile.md` — hồ sơ CycloneDX của dự án (trường bắt buộc, ánh xạ nguồn → component, quy tắc tất định).
- `contracts/sbom.workflow.yml` — phác thảo job `notices` (PR), `sbom` (release), nightly.
- IPC: `app_licenses_get` → `notices.json` đã parse (hoặc UI đọc qua asset `licenses/notices.json` nếu capability cho phép đọc `$RESOURCE/licenses/**` — chốt ở T-D07-07).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (`deny.toml`, `license-models`, workflow), SPEC-F01 (`license-obligations.md` LibRaw, DLL đi kèm — DEC-051), SPEC-M02 (`models.lock.json` 3 license), SPEC-D01 (resources `licenses/*` trong NSIS + portable), SPEC-D02/D03 (thứ tự ký/publish trong `release.yml`), SPEC-F05 (i18n).
- Rủi ro: metadata license npm/crate sai hoặc thiếu (`license-file`) → override có lý do + `approved_by` trong `THIRD_PARTY.toml` `[[override]]`.
- Rủi ro: công cụ ngoài BOM (`cargo-cyclonedx` Apache-2.0, `cargo-about` MIT/Apache, `@cyclonedx/cyclonedx-npm` Apache-2.0, `osv-scanner` Apache-2.0) — chỉ chạy CI, không phân phối; `license-checker` (11-legal/01 §4) không còn bảo trì → không dùng (Q-D07-02).
- Rủi ro pháp lý: điều khoản tái phân phối DirectML/ONNX Runtime và lựa chọn LGPL vs CDDL cho LibRaw chưa có xác nhận Legal (BLK-005, 11-legal/01 §6).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-D07-01 — Vị trí/tên tệp notices: Hiến chương 8.4 "THIRD_PARTY_NOTICES", 01_REPO_STRUCTURE `THIRD_PARTY_NOTICES.md` ở gốc, 11-legal/01 §5 `licenses/THIRD_PARTY_NOTICES.html`. Spec chốt **DEC-149**: gốc repo `.md` (sinh + drift check), installer `licenses/` (`.html` + `.txt` + `notices.json`). — Tech Lead — trước Review
- [ ] Q-D07-02 — npm: `license-checker` (11-legal/01 §4) không bảo trì; spec dùng `@cyclonedx/cyclonedx-npm` + license từ lockfile pnpm. Kiểm tương thích pnpm workspace; cập nhật 11-legal/01 §4. — QA/Release — S10
- [ ] Q-D07-03 — LibRaw: chọn LGPL-2.1 hay CDDL-1.0 (11-legal/01 §6, ADR-011 chờ duyệt); nội dung `source_offer` (link tag GitHub hay gửi theo yêu cầu 3 năm). — Legal — trước Beta
- [ ] Q-D07-04 — Có công bố SBOM công khai trên trang tải (dl.<domain>) hay chỉ trong GitHub Release/theo yêu cầu khách doanh nghiệp? Spec: đính GitHub Release + R2 (cùng installer). — PM + Legal — S10
- [ ] Q-D07-05 — Ký SBOM (minisign/khóa riêng) cho khách doanh nghiệp ở 1.0 hay v1.1? Spec: v1.1. — QA/Release — S10
