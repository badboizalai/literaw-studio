---
id: CHG-0091
title: Duyệt SPEC-D07-notices-sbom (đóng câu hỏi mở, Draft→Approved)
spec: SPEC-D07-notices-sbom
status: Approved
owner: Tech Lead
---
# CHG-0091 — Duyệt SPEC-D07-notices-sbom (Gate S1/S2)

Chủ dự án ủy quyền duyệt phạm vi v1 theo tiền lệ CHG-0001 (`8dd2b61`). Spec và plan lên v0.2 `Approved`, danh sách task `Active` với từng mục `Todo`. Phạm vi release gồm notices sinh tự động và SBOM CycloneDX 1.6 theo Hiến chương 8.4, DEC-149, STD-B13 và IMP-SEC-004. Bỏ liên kết FR-187 vì FR này thuộc giấy phép kích hoạt của sản phẩm.

## 1. Quyết định

| Câu hỏi | Quyết định và căn cứ |
|---|---|
| Q-D07-01 | Sinh `THIRD_PARTY_NOTICES.md` ở gốc để so drift. NSIS và portable đều mang `licenses/` với HTML, TXT, JSON và văn bản đầy đủ, theo DEC-149 và D01. |
| Q-D07-02 | Dùng graph pnpm đã khóa và metadata/văn bản gói đã cài. Tính cả runtime có mã trong Vite bundle dù khai báo dev (Svelte hiện nằm ở `devDependencies`). Lockfile thiếu license và cyclonedx-npm dùng cây npm, nên D07 xuất CycloneDX chung từ nguồn pnpm và kiểm bằng fixture. [Tài liệu pnpm](https://pnpm.io/cli/install), [CycloneDX npm](https://github.com/CycloneDX/cyclonedx-node-npm#usage). |
| Q-D07-03 | Giữ nhánh LGPL-2.1-only, LibRaw 0.22.3 link động và DLL thay được theo ADR-011, DEC-002, SPEC-F01 và commit submodule hiện tại. Gói nguồn tương ứng (commit, script/cấu hình build, mọi bản vá) tải cạnh binary trên hai kênh release. Legal xác nhận nội dung và EULA trước phân phối. [LGPL-2.1, §4 và §6](https://spdx.org/licenses/LGPL-2.1-only.html). |
| Q-D07-04 | Đính SBOM, `.sha256` và dòng `SHA256SUMS.txt` cùng installer trên GitHub Release và R2 theo kênh/phiên bản D05. Trang tải riêng hoãn sau v1. |
| Q-D07-05 | Hoãn chữ ký riêng của SBOM tới sau v1 (xét từ v1.1). v1 dùng checksum cho SBOM và giữ thứ tự ký installer/updater theo DEC-131. |

## 2. Đồng bộ hợp đồng

- Cargo dùng đồ thị Windows release của `literaw-app` từ `cargo metadata --locked` và bằng chứng từ `cargo-about`. Chính sách Cargo, npm, tệp khai tay và model áp theo nguồn tương ứng. Gate model lấy lock v2, đúng các trường của `LockEntry`, và tái dùng `speclint models --profile release`. Model tải từ CDN vẫn được ghi theo hash lock.
- Phân biệt đường dẫn source, stage và payload cuối. DLL vendor dùng hash ghim; DLL tự build dùng hash độc lập từ stage đã ký. Coverage đối chiếu từng payload NSIS/portable cuối, có kiểm tệp thiếu/thừa/trùng. Tất định được đo với cùng byte artefact; Markdown drift không phụ thuộc thời điểm, tag hay hash artefact. Job SBOM thuộc luồng installer, còn workflow `release.yml` đã merge hiện chỉ có job phát hành model thủ công.
- Giữ màn hình Giấy phép offline theo thiết kế gốc. Tái dùng kiểu asset cùng origin của U06 và menu U01 để tránh mở quyền filesystem. Dùng key `common.menu.help.open_source_licenses` và `common.licenses.*` theo schema F05, tái dùng nhãn license model đã có. P01–P05/P13 không có giao điểm hợp đồng với D07; thiết kế này không cần thêm IPC, mã lỗi, node, đường dẫn params hay sidecar.
- Hoãn sau v1 job SBOM/OSV nightly, tìm kiếm không dấu, trang tải riêng, ký SBOM, provenance và Scorecard. Yêu cầu, tiêu chí và test của job nightly đã gỡ khỏi spec v0.2 (bản v0.1 còn trong git); các ID còn lại giữ nguyên số nên dãy số có khoảng trống. Các gate F00 tiếp tục áp dụng.

## 3. Rủi ro và bằng chứng còn thiếu

- Legal cần xác nhận gói nguồn/hướng dẫn thay DLL/EULA LibRaw, quyền tái phân phối DirectML/ONNX Runtime và giấy phép model/asset thực tế trước khi RC/Beta được phát hành ra ngoài. Gate này duyệt thiết kế, bằng chứng Legal ghi ở T-D07-09.
- T-D07-01/T-D07-03 phải xác minh phạm vi graph pnpm so với bộ module Vite đã bundle. T-D07-08 phụ thuộc luồng đóng gói, ký và xuất bản D01/D02/D03/D05; cần chứng cứ trên payload Windows thật.
- `verification.md` còn Draft. Đồng bộ chỉ mục spec và bảng quyết định ở đợt tài liệu sau.
