---
id: PLAN-D07
spec: SPEC-D07
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D07

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.4 Không lộ dữ liệu | Đạt | SBOM/notices không có đường dẫn máy build, biến môi trường hay secret |
| 5 i18n | Đạt | Chuỗi UI qua locale vi/en; văn bản license giữ nguyên gốc |
| 8.1–8.3 License | Đạt | Chính sách theo nguồn; Legal duyệt điều khoản phân phối trước khi phát hành |
| 8.4 THIRD_PARTY_NOTICES tự sinh, kèm installer | Đạt | Bản Markdown kiểm drift; HTML/TXT/JSON và văn bản gốc kèm NSIS/portable |
| 10 Test-first | Đạt | Fixture workspace và test check/coverage trước công cụ |
| 13 Quy trình | Đạt | Lệch notices chặn merge; lỗi SBOM chặn publish |

## 2. Thiết kế

### 2.1 Vị trí mã
```
tools/notices/
  src/main.rs          # check | generate | coverage | sbom | validate
  src/sources/{cargo.rs,npm.rs,toml.rs,models.rs}
  src/model.rs
  src/policy.rs
  src/coverage.rs
  src/render/{html.rs,txt.rs,md.rs,json.rs}
  src/cyclonedx.rs
  schema/              # schema CycloneDX 1.6 và các schema $ref, ghim SHA-256
  tests/fixtures/mini-workspace/
third_party/THIRD_PARTY.toml
third_party/first_party.toml
third_party/licenses/
third_party/libraw-notices/
crates/literaw-app/resources/licenses/    # sinh trước đóng gói; ánh xạ tới licenses/
ui/public/licenses/                      # bản sinh notices.json + texts/, phục vụ cùng origin
ui/src/lib/help/OpenSourceLicenses.svelte
```

### 2.2 Đầu vào và kiểm chính sách

- Rust: lấy đồ thị từ `cargo metadata --locked` theo target `x86_64-pc-windows-msvc` và feature của build `literaw-app`; lấy bằng chứng license từ `cargo-about`. Dùng hồ sơ release/D01 để loại crate dev/build khỏi notices. Giữ nguyên gate `deny.toml` của F00.
- npm: duyệt importer `ui` và snapshot trong `pnpm-lock.yaml`, đối chiếu module có mặt trong đầu ra Vite để bao phủ cả runtime khai báo dev. Lấy license, copyright và tệp license từ các gói đã cài bằng `pnpm install --frozen-lockfile`; không dựng cây phụ thuộc npm thứ hai. Ghim allowlist npm trong `tools/notices` theo danh sách ở `11-legal/01` §4. T-D07-01 xác minh đầu vào và T-D07-03 kiểm bằng fixture, gồm runtime Svelte khai báo dev. Đồ thị Cargo/npm đều có mục dev/build-only `scope: excluded`.
- Native/data: `THIRD_PARTY.toml` kiểm theo schema và chính sách cùng nguồn. SPDX `AND` phải đạt mọi nhánh; với `OR` ghi nhánh được dùng và lấy văn bản tương ứng. Override cần bằng chứng, lý do, người duyệt và hạn rà soát, không cấp phép thay cho gate hiện có.
- Model: dùng khóa thực tế của release, cùng định dạng v2 với `models/models.lock.json`, và lệnh `cargo run -p speclint --locked -- models --lock <lock> --profile release`. Đọc `ship`, `dev_only`, `licenses.{code,weights,dataset}.id`, `attribution`, `notice_files` và `files[].{name,size,sha256,bundled,url_path}`. Ghi model ship qua gate và tình trạng thu hồi từ lock; trạng thái có mặt trên máy thuộc M02. File kèm bundle đối chiếu byte thực tế; file chỉ tải từ CDN dùng hash lock.
- Trước PR check, tạo Markdown từ đầu vào đã khóa. Không ghi ngày/giờ, phiên bản tag hay SHA-256 artefact build vào Markdown, để commit chỉ đổi khi dữ liệu thông báo đổi. Coverage của artefact chỉ chạy ở luồng installer. JSON và SBOM theo thứ tự và thời điểm ở `contracts/sbom-profile.md`.

### 2.3 Thứ tự phát hành và UI

1. Build UI để lấy danh sách module Vite, rồi kiểm chính sách và sinh notices trước lượt build đóng gói của Tauri. Xác nhận lượt đóng gói dùng cùng graph module; các asset notices được nạp khi mở màn hình. Cùng một lần sinh cấp `licenses/` cho NSIS/portable và `notices.json` + `texts/` cho Vite. Gói kèm `licenses/LibRaw/LICENSE.LGPL`, `SOURCE-OFFER.txt` trỏ tới gói nguồn đúng phiên bản cạnh binary, và `REPLACE_DLL.md`. Gói nguồn gồm commit LibRaw, script/cấu hình build và mọi bản vá.
2. D01 stage runtime; D02 ký DLL do dự án build ở stage và ký exe/uninstaller/setup qua `signCommand` (DEC-131). Ghi SHA-256 DLL tự build từ stage đã ký trước khi đóng gói. Với DLL vendor dùng hash ghim của byte phân phối; giữ chữ ký vendor. Portable lấy cùng payload runtime đã hoàn tất ký.
3. Sau build và Authenticode, đọc payload đã cài từ từng biến thể NSIS trong thư mục sạch và payload portable đã giải nén; kiểm manifest theo biến thể và độ phủ. Đối chiếu DLL với manifest nguồn hoặc hash stage độc lập và model với model lock. SBOM lấy hash của byte cuối. D03 tạo minisign của installer sau Authenticode; cả SBOM và bước ký D03 phải xong trước publish. SBOM không sửa byte installer đã ký.
4. Publish installer/portable, gói nguồn LibRaw, SBOM, `.sha256` và `SHA256SUMS.txt` qua luồng GitHub Release/R2 hiện có của thiết kế D01/D03/D05. D07 nối vào luồng installer theo tag khi D01/D02/D03 có mặt. Job `models` chạy thủ công ở `release.yml` có luồng riêng.
5. Mục `common.menu.help.open_source_licenses` lazy-load màn hình theo cách AppShell mở các dialog. Đọc asset cùng origin qua Vite như guide; văn bản license render như text. A11y và i18n theo spec §6. Giới thiệu → Model AI & giấy phép của M02 vẫn sở hữu trạng thái runtime model.

## 3. Contracts
- `contracts/third-party.schema.json`, `contracts/THIRD_PARTY.example.toml`, `contracts/notices.schema.json`, `contracts/sbom-profile.md`, `contracts/sbom.workflow.yml`.
- Hợp đồng D01 về payload/biến thể, DEC-131 về bước ký và hợp đồng lock v2 của M02 là đầu vào. D07 chỉ bổ sung quy tắc notices và SBOM.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Gộp nguồn, dev-only excluded, runtime từ devDependencies, policy fail, schema TOML | TC-UNIT-SBOM-001…003, TC-UNIT-SBOM-008 |
| Integration | Coverage payload cuối, nội dung notices, tất định từ cùng byte trên hai runner, drift PR, schema/publish release thử | TC-INT-SBOM-001…006 |
| E2E | Mở giấy phép offline qua menu, bàn phím, vi/en, đọc được đầy đủ | TC-E2E-SBOM-001 |
| Perf | Mở màn hình, ngân sách job, kích thước | TC-PERF-SBOM-001, TC-PERF-SBOM-002 |
| Thủ công | Legal duyệt notices, nguồn LibRaw/EULA và quyền tái phân phối | verification §3 |

## 5. Rollout
- Bật gate drift khi bản `THIRD_PARTY_NOTICES.md` đầu tiên đã được sinh và rà soát.
- Chạy luồng release thử trên tag RC và kiểm artefact Windows. T-D07-09 ghi bằng chứng Legal trước khi release ra ngoài.
- Hoãn sau v1 các hạng mục ở spec §2, gồm SBOM/OSV nightly, chữ ký riêng và trang tải riêng.

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| Phân loại gói npm theo tên nhóm dependency bỏ sót runtime | Kiểm graph và module có trong bundle theo T-D07-01; test gói khai báo dev nhưng được đóng gói |
| Metadata license sai hoặc thiếu | Chặn khi thiếu bằng chứng; override có phê duyệt và hạn rà soát |
| Hash khác sau ký và đóng gói | Hash từ stage đã ký và kiểm lại NSIS/portable cuối theo AC-D07-04/08 |
| Pháp lý hoặc luồng installer chưa sẵn sàng | T-D07-08 chờ các task D01/D02/D03/D05; T-D07-09 chờ Legal xác nhận |
