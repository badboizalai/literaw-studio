---
id: SPEC-D07
title: Thông báo bên thứ ba (THIRD_PARTY_NOTICES) sinh tự động + SBOM CycloneDX cho mỗi bản phát hành
status: Approved
version: 0.2
owner: QA/Release Engineer (A/R) · Tech Lead (C) · Legal (C — nội dung nghĩa vụ license) · Frontend (R — màn hình Giấy phép)
refs:
  fr: []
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
Bản cài LiteRAW đóng gói hàng trăm crate Rust, gói npm trong webview, DLL C/C++ (LibRaw LGPL-2.1, ONNX Runtime, DirectML, libjpeg-turbo, zlib), dữ liệu (lensfun DB CC-BY-SA, font OFL, LUT/preset) và model AI. Phân phối thương mại đòi hỏi: (1) **thông báo bản quyền + văn bản license** đầy đủ kèm installer và xem được trong app; (2) **nghĩa vụ LGPL** cho LibRaw (nguồn, cách thay DLL — ADR-004, DEC-002); (3) **SBOM CycloneDX** đính kèm mỗi release để khách doanh nghiệp/QA kiểm chuỗi cung ứng. Spec này biến các việc đó thành **một công cụ + một job CI** chạy tất định, fail khi thiếu license hoặc có thành phần không khai báo. Người hưởng lợi: Legal, QA/Release, khách studio/doanh nghiệp, cộng đồng OSS.

## 2. Phạm vi
- Trong phạm vi:
  - Công cụ `tools/notices` (Rust bin) — gộp nguồn, kiểm chính sách, sinh notices (HTML/TXT/JSON/MD) và SBOM CycloneDX 1.6 JSON (DEC-149).
  - Nguồn: `cargo metadata --locked` + `cargo-about` (Rust), đồ thị `pnpm-lock.yaml` + metadata và văn bản license của gói cài bằng pnpm khóa phiên bản (UI), `third_party/THIRD_PARTY.toml` khai báo tay (DLL/dữ liệu/font/LUT/redistributable), `models/models.lock.json` (model AI, 3 lớp license).
  - Kiểm độ phủ: mọi tệp trong thư mục bundle NSIS/portable phải thuộc một component hoặc danh sách tệp first-party.
  - Đầu ra installer: `licenses/THIRD_PARTY_NOTICES.html`, `.txt`, `notices.json`, văn bản license đầy đủ (`licenses/texts/<id>.txt`), `licenses/LibRaw/` (LGPL-2.1, link gói mã nguồn tương ứng, hướng dẫn thay `libraw.dll`).
  - Repo: `THIRD_PARTY_NOTICES.md` ở gốc sinh tự động + CI kiểm không lệch.
  - SBOM `literaw-studio-<ver>-windows-x64.cdx.json` đính GitHub Release + R2 + `SHA256SUMS.txt`; job `sbom` trong luồng phát hành installer của `release.yml` và job `notices` kiểm PR.
  - Màn hình "Trợ giúp → Giấy phép mã nguồn mở" (danh sách theo nhóm và văn bản license từ asset cục bộ cùng origin).
- **Ngoài phạm vi (Out of scope):**
  - Chính sách allow/deny license cho crate (`deny.toml` — SPEC-F00) và license gate model (SPEC-F00 `license-models`, SPEC-M02) — D07 **tái dùng** kết quả, không định nghĩa lại.
  - Header `SPDX-License-Identifier` trong mọi tệp mã / REUSE lint (CHK-LEG-LIC — theo dõi ở F00).
  - Hoãn sau v1: ký SBOM (xét từ v1.1), SLSA provenance, Scorecard (CHK-SEC-SLSA), job SBOM/OSV nightly, trang tải riêng cho SBOM và tìm kiếm không dấu trong màn hình Giấy phép.
  - Quét lỗ hổng để chặn phát hành thuộc SPEC-F00 (NFR-043).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D07-01 | Ubiquitous | `tools/notices` SHALL nhận 4 nguồn (Cargo, npm, `THIRD_PARTY.toml`, `models.lock.json`) và sinh **một** danh sách component chuẩn hóa `{name, version, purl?, kind, licenses (SPDX expression), copyright, source_url, hashes?, shipped_files[], obligations[]}`; component trùng (cùng purl) SHALL được gộp. | DEC-149, 11-legal/01 §5 |
| REQ-D07-02 | Ubiquitous | Mỗi component được phân phối SHALL có biểu thức license SPDX hợp lệ và văn bản license tương ứng; component Cargo/npm chỉ dùng lúc build/dev SHALL bị loại khỏi notices nhưng vẫn ghi trong SBOM với `scope: excluded`. Gói npm có mã trong bundle (ví dụ runtime Svelte) SHALL được tính là phân phối, kể cả khi khai báo ở `devDependencies`. | Constitution 8.1, 8.4 |
| REQ-D07-03 | Unwanted | IF một component phân phối thiếu license, vi phạm chính sách của nguồn tương ứng (Cargo dùng `deny.toml`, npm dùng npm allowlist, tệp khai tay dùng `THIRD_PARTY.toml.policy`), có `NOASSERTION`, hoặc model không qua gate 3 lớp THEN `tools/notices check` SHALL fail với danh sách component và lý do. | Constitution 8.1–8.3, NFR-045 |
| REQ-D07-04 | Ubiquitous | Mục `THIRD_PARTY.toml` SHALL có `name`, `version`, `spdx`, `source_url`, `files` (đường dẫn/glob tương đối trong bundle), `obligations`, `approved_by`, `approved_on`. Mỗi tệp nhị phân SHALL có đường dẫn chính xác và SHA-256 ghim, hoặc `hash_source = "signed-stage"` cho DLL tự build/ký, với SHA-256 lấy từ bước stage đã ký. Mục LGPL SHALL có `linking = "dynamic"` và `source_offer` trỏ tới thông báo nguồn kèm gói. | contracts/third-party.schema.json, ADR-004 |
| REQ-D07-05 | Event | WHEN `coverage --bundle <dir>` chạy trên payload đã cài NSIS hoặc đã giải nén portable, hệ thống SHALL ánh xạ mỗi tệp tới đúng một component hoặc mục first-party (`first_party.toml`), đối chiếu tệp bắt buộc theo biến thể D01 và SHALL fail nếu thiếu tệp, ánh xạ trùng/thiếu hoặc hash khác giá trị từ manifest, model lock hay stage đã ký. | IMP-PKG-002, CHK-SEC-SBOM |
| REQ-D07-06 | Ubiquitous | Notices SHALL gồm: tên + phiên bản + license + copyright mỗi component; văn bản license đầy đủ (gộp bản giống nhau); mục riêng LibRaw theo LGPL-2.1-only (ADR-004/ADR-011), link tải mã nguồn tương ứng và hướng dẫn thay `libraw.dll`; ghi công lensfun DB (CC-BY-SA, tách thư mục — DEC-057); model `ship: true` với metadata phát hành từ lock và 3 license code/weights/dataset + attribution (REQ-M02-21). | Constitution 8.2, 8.4, DEC-002 |
| REQ-D07-07 | Ubiquitous | Đầu ra SHALL tất định: cùng dữ liệu nguồn, phiên bản công cụ, byte artefact phát hành và `SOURCE_DATE_EPOCH` → byte giống nhau theo `contracts/sbom-profile.md`. Bản Markdown kiểm drift SHALL không chứa timestamp, hash artefact build hoặc phiên bản lấy từ tag. | DEC-149 |
| REQ-D07-08 | Event | WHEN một PR thay đổi đầu vào, chính sách hoặc công cụ sinh notices (gồm lockfile Cargo/pnpm, manifest đóng gói và model lock), CI SHALL chạy `tools/notices check` + sinh `THIRD_PARTY_NOTICES.md` và fail nếu tệp ở gốc repo lệch bản sinh (`git diff --exit-code`). | DEC-149, NFR-043 |
| REQ-D07-09 | Ubiquitous | SBOM SHALL theo CycloneDX 1.6 JSON, hợp lệ với schema chính thức (vendored, ghim hash), có `metadata.component` = LiteRAW Studio (version, purl `pkg:generic/literaw-studio@<ver>`), `components[]` gồm crate/npm/DLL/data/font/model (model dùng `type: machine-learning-model`, dataset ghi license qua `properties`), `dependencies[]` cho Rust và npm, và SHA-256 cho mỗi tệp nhị phân phân phối theo `contracts/sbom-profile.md`. | STD-B13, CHK-SEC-SBOM |
| REQ-D07-10 | Event | WHEN workflow `release.yml` chạy cho tag `v*.*.*`, luồng installer SHALL sinh notices trước build UI/đóng gói; job `sbom` SHALL kiểm payload của artefact cuối (sau Authenticode nếu áp dụng), validate schema, rồi đính SBOM, `.sha256` và dòng `SHA256SUMS.txt` cùng bản phát hành trên GitHub và R2. Cổng này SHALL chặn publish nếu lỗi; giữ thứ tự ký theo DEC-131. | 01_CI_CD §4, 07_SEC §7, NFR-041 |
| REQ-D07-11 | Event | WHEN người dùng mở "Trợ giúp → Giấy phép mã nguồn mở", UI SHALL đọc `licenses/notices.json` từ asset cùng origin (không mạng), hiển thị danh sách nhóm theo loại (thư viện, DLL, dữ liệu, font, model AI) và mở văn bản license đầy đủ khi chọn; trang SHALL tải ≤ 500 ms với ≤ 2 000 component. | Constitution 8.4, 11-legal/01 §5 |
| REQ-D07-12 | Ubiquitous | Mọi chuỗi giao diện của màn hình Giấy phép SHALL dùng key i18n vi/en; nội dung license (văn bản pháp lý gốc) SHALL hiển thị nguyên văn tiếng Anh/ngôn ngữ gốc, kèm lời giải thích quyền thay DLL cho LibRaw/LGPL theo ngôn ngữ UI. | Constitution 5.1, NFR-057 |
| REQ-D07-14 | Ubiquitous | SBOM và notices SHALL không chứa đường dẫn tuyệt đối của máy build, tên người dùng runner, biến môi trường hay secret; đường dẫn tệp trong SBOM SHALL tương đối với gốc bundle. | Constitution 1.4, 06_ENV §3 |
| REQ-D07-15 | Unwanted | IF gói npm phân phối cùng `ui/` (từ `pnpm-lock.yaml` và đầu ra build) có license thiếu/`UNLICENSED`/ngoài npm allowlist THEN `tools/notices check` SHALL fail (D07 sở hữu gate npm; các gate F00 giữ theo Q7 F00). | Constitution 8.1, F00 Q7 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D07-01** (REQ-D07-01, -02) — Given fixture workspace nhỏ (3 crate, 2 gói npm, 1 DLL, 1 font, 1 model), When `tools/notices generate`, Then danh sách có đúng 7 component phân phối, dev-dependency nằm trong SBOM với `scope: excluded` và vắng khỏi notices; purl trùng được gộp.
  - Kiểm chứng: TC-UNIT-SBOM-001
- **AC-D07-02** (REQ-D07-03) — Given fixture có crate `GPL-3.0-only`, gói npm `UNLICENSED`, mục TOML thiếu `spdx`, model weights `CC-BY-NC-4.0`, When `check`, Then exit ≠ 0 và báo đúng 4 lỗi với tên + lý do; bỏ từng lỗi → hết lỗi tương ứng.
  - Kiểm chứng: TC-UNIT-SBOM-002
- **AC-D07-03** (REQ-D07-04) — Given `third_party/THIRD_PARTY.toml`, When validate theo `contracts/third-party.schema.json`, Then hợp lệ; mục LibRaw có `linking = "dynamic"`, `source_offer`, `hash_source = "signed-stage"` cho `libraw.dll`; xóa `approved_by` → lỗi.
  - Kiểm chứng: TC-UNIT-SBOM-003
- **AC-D07-04** (REQ-D07-05) — Given payload NSIS và portable cuối từ Windows CI, When `coverage`, Then 100% tệp được ánh xạ; thêm `extra.dll` không khai báo, thiếu tệp đã duyệt, chồng glob hoặc sửa 1 byte DLL vendor/DLL đã ký ở stage → fail nêu đúng tệp.
  - Kiểm chứng: TC-INT-SBOM-001
- **AC-D07-05** (REQ-D07-06) — Given notices sinh cho bản release, When đọc `THIRD_PARTY_NOTICES.txt`, Then có văn bản license đầy đủ (gộp bản giống nhau), mục LibRaw có link tải nguồn tương ứng bản phát hành (tag, script/cấu hình build và mọi bản vá) + hướng dẫn thay DLL, ghi công lensfun, mỗi model ship có 3 license; Legal duyệt checklist.
  - Kiểm chứng: TC-INT-SBOM-002
- **AC-D07-06** (REQ-D07-07, -14) — Given cùng commit, đầu vào từ cả hai hệ sinh thái và cùng byte artefact đã ký, When chạy trên Ubuntu và Windows với cùng `SOURCE_DATE_EPOCH`, Then SBOM/notices giống byte (so sha256); grep đường dẫn tuyệt đối (`[A-Z]:\\`, `/home/`, `/Users/`, `runneradmin`) = 0.
  - Kiểm chứng: TC-INT-SBOM-003
- **AC-D07-07** (REQ-D07-08) — Given PR nâng 1 crate trong `Cargo.lock` mà không cập nhật `THIRD_PARTY_NOTICES.md`, When CI, Then job `notices` fail với diff; chạy `cargo run -p notices --locked -- generate --repo-md THIRD_PARTY_NOTICES.md` rồi commit → xanh.
  - Kiểm chứng: TC-INT-SBOM-004
- **AC-D07-08** (REQ-D07-09) — Given SBOM release, When validate bằng schema CycloneDX 1.6 vendored, Then hợp lệ; có `metadata.component`, mọi SHA-256 khớp tệp được phân phối (gồm DLL, model và installer/portable cuối), model có `type: machine-learning-model`, `dependencies` không rỗng cho Rust/npm.
  - Kiểm chứng: TC-INT-SBOM-005
- **AC-D07-09** (REQ-D07-10) — Given tag thử `v0.9.0-rc.1` trên nhánh thử release, When `release.yml` chạy, Then installer và portable chứa `licenses/THIRD_PARTY_NOTICES.html|txt`, `notices.json`, `texts/`, `LibRaw/`; release thử có `*.cdx.json`, `.sha256`, dòng `SHA256SUMS.txt` và gói nguồn LibRaw trên GitHub và R2; cố ý làm `coverage` fail → không có bước publish nào chạy.
  - Kiểm chứng: TC-INT-SBOM-006
- **AC-D07-10** (REQ-D07-11, -12) — Given app đã cài, mạng chặn, When mở Trợ giúp → Giấy phép, chọn LibRaw bằng bàn phím, Then văn bản LGPL-2.1 mở được, tải ≤ 500 ms (Tier B, 2 000 component giả lập), chuỗi UI vi/en đủ key.
  - Kiểm chứng: TC-E2E-SBOM-001, TC-PERF-SBOM-001
- **AC-D07-12** (REQ-D07-15) — Given fixture pnpm workspace và package metadata đã cài có gói production MIT, gói production `UNLICENSED` và gói GPL-3.0 xuất hiện trong đầu ra build dù khai báo dev, When `tools/notices check`, Then exit ≠ 0 và báo đúng 2 gói vi phạm với tên + license; bỏ chúng → exit 0; công cụ không có trong bundle phân phối.
  - Kiểm chứng: TC-UNIT-SBOM-008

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
- Key i18n mới (chuỗi vi/en): `common.menu.help.open_source_licenses`, `common.licenses.{title,group_library,group_dll,group_data,group_font,group_model,version,license,copyright,source,view_text,libraw_note,empty,unavailable}`. Tái dùng `common.button.close` và nhãn 3 lớp license model ở `common.dialog.model_download.license_{code,weights,dataset}`. Help menu theo tooltip của shell (TT-05), dùng `common.shell.menu` cho nút menu.
- T-D07-07 thêm mục sổ hướng dẫn vi/en cùng anchor: `00-gioi-thieu#giay-phep-ma-nguon-mo`, `12-cau-hoi-thuong-gap#thay-thu-vien-libraw`.
- Văn bản license gốc không dịch (giá trị pháp lý); `libraw_note` giải thích quyền thay DLL bằng ngôn ngữ giao diện.
- A11y: danh sách và nút xem license dùng bàn phím được, văn bản license trong vùng cuộn có tiêu đề, tương phản AA.

## 7. Dữ liệu & hợp đồng
- `contracts/third-party.schema.json` — schema `third_party/THIRD_PARTY.toml` (đọc dưới dạng JSON tương đương).
- `contracts/THIRD_PARTY.example.toml` — mẫu mục LibRaw, ONNX Runtime, DirectML, libjpeg-turbo, lensfun DB, font.
- `contracts/notices.schema.json` — `licenses/notices.json` (UI đọc).
- `contracts/sbom-profile.md` — hồ sơ CycloneDX của dự án (trường bắt buộc, ánh xạ nguồn → component, quy tắc tất định).
- `contracts/sbom.workflow.yml` — phác thảo job `notices` (PR), `sbom` (release installer).
- UI đọc bản sao `notices.json` và `texts/` sinh cùng lượt ở `ui/public/licenses/`, theo cách Vite đóng gói guide. Lỗi tải/parse dùng `common.licenses.unavailable`. D07 dùng asset tĩnh cùng origin; IPC, capability, mã lỗi F04, node, params và sidecar nằm ngoài phạm vi.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (`deny.toml`, `license-models`, workflow), SPEC-F01 (`license-obligations.md` LibRaw, DLL đi kèm — DEC-051), SPEC-M02 (`models.lock.json` 3 license), SPEC-D01 (resources `licenses/*` trong NSIS + portable), SPEC-D02/D03 (thứ tự ký/publish trong `release.yml`), SPEC-F05 (i18n).
- Rủi ro: metadata license npm/crate sai hoặc thiếu (`license-file`) → `[[override]]` có bằng chứng, lý do, người duyệt và hạn rà soát.
- Rủi ro: phạm vi npm có thể thiếu runtime từ devDependencies. T-D07-01 đối chiếu với module thực sự được đưa vào Vite bundle và xác minh các công cụ CI-only trước khi ghim.
- Cổng Legal trước khi phân phối bản RC/Beta ra ngoài: xác nhận gói nguồn LibRaw, cách thay DLL, nội dung EULA (BLK-005) và quyền tái phân phối ONNX Runtime, DirectML cùng các asset thực tế (11-legal/01 §6). Gate S1/S2 duyệt thiết kế; bằng chứng duyệt phát hành ghi ở `verification.md`.

## 9. Câu hỏi mở
- [x] Q-D07-01 — Sinh `THIRD_PARTY_NOTICES.md` ở gốc repo và kiểm drift; NSIS/portable mang `licenses/` với HTML, TXT, JSON và văn bản đầy đủ. DEC-149 và Hiến chương 8.4 xác định các đầu ra này.
- [x] Q-D07-02 — Dùng đồ thị của pnpm workspace khóa phiên bản và lấy license từ metadata/văn bản của gói đã cài. `pnpm-lock.yaml` hiện có đồ thị và integrity nhưng thiếu license; `@cyclonedx/cyclonedx-npm` dựa vào cây npm. `tools/notices` ghi CycloneDX chung; T-D07-01 và T-D07-03 kiểm độ phủ theo bundle Vite.
- [x] Q-D07-03 — LibRaw 0.22.3 dùng nhánh LGPL-2.1-only và DLL thay được theo ADR-011, DEC-002. Kèm link trực tiếp tới gói nguồn tương ứng cạnh binary (tag/commit, script/cấu hình build và mọi bản vá), vì đây là đường nguồn đã có trong SPEC-F01. Legal xác nhận gói và EULA trước khi phân phối.
- [x] Q-D07-04 — Đính SBOM và checksum cùng installer ở GitHub Release và R2 theo đường dẫn kênh/phiên bản D05. Đây là hai kênh release đã chọn; trang tải riêng cho SBOM hoãn sau v1.
- [x] Q-D07-05 — Hoãn ký SBOM tới sau v1 (xét từ v1.1). v1 công bố checksum của SBOM, giữ quy trình ký installer/updater theo D02/D03.
