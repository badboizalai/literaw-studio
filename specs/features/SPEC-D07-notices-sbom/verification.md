---
id: VER-D07
spec: SPEC-D07
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D07

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D07-01 | REQ-D07-01, -02 | TC-UNIT-SBOM-001 | Pass (thu nguồn) | `cargo test -p notices`: `check --list` có 7 component phân phối và 3 mục `excluded`; purl Cargo được gộp. `generate` (fixture): `notices.json` đúng 7 component, SBOM ghi `cc`/`proptest`/`vitest` là `scope: excluded` (T-D07-05). |
| AC-D07-02 | REQ-D07-03 | TC-UNIT-SBOM-002 | Pass (fixture) | `cargo test -p notices`: báo đúng 4 lỗi theo nguồn; sửa từng mục loại đúng lỗi tương ứng. Model `ship=true, dev_only=true` bị gate release từ chối. |
| AC-D07-03 | REQ-D07-04 | TC-UNIT-SBOM-003 | Pass (manifest + fixture) | `cargo test -p notices`: schema và `notices check` chấp nhận `third_party/THIRD_PARTY.toml` (LibRaw dynamic, source offer, `signed-stage` cho DLL tự build, phủ 1:1 với `packaging/bundle-manifest.json` cùng `third_party/first_party.toml`) và từ chối khi bỏ `approved_by`. Hash vendor DLL (ORT/DirectML/CRT) dùng placeholder chờ T-D01-02. |
| AC-D07-04 | REQ-D07-05 | TC-INT-SBOM-001 | Chưa chạy | |
| AC-D07-05 | REQ-D07-06 | TC-INT-SBOM-002 | Pass (manifest + văn bản nguồn) | `cargo test -p notices --test manifest`: `third_party/libraw-notices/{SOURCE-OFFER.txt,REPLACE_DLL.md}` đủ commit LibRaw 0.22.3, script build và hướng dẫn thay DLL; `third_party/licenses/{LGPL-2.1-only,CC-BY-SA-3.0}.txt` khớp byte nguồn ghim. T-D07-05: `THIRD_PARTY_NOTICES.txt` (fixture) đủ văn bản license (gộp bản giống nhau), mục LibRaw, ghi công lensfun, 3 license model. Legal duyệt chờ T-D07-09. |
| AC-D07-06 | REQ-D07-07, -14 | TC-INT-SBOM-003 | Một phần (chỉ Ubuntu) | `cargo test -p notices`: hai lần sinh cùng `SOURCE_DATE_EPOCH` giống byte, không có đường dẫn máy build, đường dẫn cài vào dữ liệu thì `generate` fail. Chưa so với Windows. |
| AC-D07-07 | REQ-D07-08 | TC-INT-SBOM-004 | Chưa chạy | |
| AC-D07-08 | REQ-D07-09 | TC-INT-SBOM-005 | Pass (fixture) | `cargo test -p notices`: SBOM hợp lệ theo schema 1.6 vendored (ghim `SHA256SUMS`), hash payload/installer/model khớp. Repo thật: `generate` sinh SBOM hợp lệ, chưa có hash payload (chờ T-D07-08 trên bản build Windows). |
| AC-D07-09 | REQ-D07-10 | TC-INT-SBOM-006 | Chưa chạy | |
| AC-D07-10 | REQ-D07-11, -12 | TC-E2E-SBOM-001, TC-PERF-SBOM-001 | Pass (unit, Chromium E2E/Perf) | `pnpm -C ui exec vitest run --configLoader runner tests/help/licenses.test.ts` (5/5 pass: gom nhóm 5 loại, LibRaw note vi/en + toàn văn LGPL-2.1 không dịch, 3 lớp license model, lỗi tải/parse, danh sách rỗng, đóng bằng Escape/nút Đóng); `pnpm i18n:check` (0 lỗi), `pnpm guide:lint` (0 lỗi, anchor `#giay-phep-ma-nguon-mo` và `#thay-thu-vien-libraw` đủ vi/en). `pnpm e2e licenses --workers=1` (Chromium trên WSL, 2/2 pass): đọc toàn văn LGPL của LibRaw khi chặn mạng ngoài, đóng bằng Escape sau khi tải, và đạt ngưỡng ≤ 500 ms / ≤ 10 MB với 2 000 component giả lập. |
| AC-D07-12 | REQ-D07-15 | TC-UNIT-SBOM-008 | Pass (fixture + trace Vite) | `cargo test -p notices`: báo đúng 2 gói vi phạm, gồm runtime khai báo dev. Build Vite thực có 79 module từ 7 gói npm phân phối, gồm Svelte; đối chiếu lock và metadata pnpm thành công. |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SBOM-001…003, TC-UNIT-SBOM-008, TC-INT-SBOM-001…006, TC-E2E-SBOM-001, TC-PERF-SBOM-001…002. Checklist liên quan: CHK-SEC-SBOM, CHK-LEG-LIC.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Job sbom (release) | ≤ 4 phút | | windows-latest | |
| Job notices (PR) | ≤ 2 phút | | ubuntu-latest | |
| `licenses/` trong installer | ≤ 3 MB | | artefact | |
| Mở màn hình Giấy phép | ≤ 500 ms | | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng. **Legal review** notices bản RC: LibRaw (LGPL-2.1-only, gói nguồn tương ứng trên GitHub/R2, hướng dẫn thay DLL và EULA), DirectML/ONNX Runtime (tái phân phối), lensfun DB (CC-BY-SA), font OFL, model AI 3 license — người duyệt: Legal.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en `common.licenses.*`  - [x] menu `common.menu.help.open_source_licenses` và tooltip nút menu theo F05/U01  - [x] guide `00-gioi-thieu#giay-phep-ma-nguon-mo`, `12-cau-hoi-thuong-gap#thay-thu-vien-libraw`  - [x] bàn phím/AA

## 5. Hiến chương
- [ ] Điều 1.4, 5, 8.1–8.4, 10, 13 đạt; CHK-SEC-SBOM, CHK-LEG-LIC tick.

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-D07-01…05 đã chốt tại Gate S1/S2 (CHG-0091). Bằng chứng thực thi, Windows RC và xác nhận Legal đang chờ.
- Hoãn sau v1: SBOM/OSV nightly, ký SBOM riêng, trang tải riêng và tìm kiếm không dấu trong màn hình Giấy phép.

## 7. Ký duyệt
QA/Release: ___  Tech Lead: ___  Legal: ___
