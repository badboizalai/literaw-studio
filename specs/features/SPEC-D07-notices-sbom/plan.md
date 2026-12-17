---
id: PLAN-D07
spec: SPEC-D07
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-D07

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.4 Không lộ dữ liệu | Đạt | SBOM/notices không đường dẫn tuyệt đối/secret (REQ-D07-14) |
| 5 i18n | Đạt | Chuỗi UI qua key; văn bản license giữ nguyên gốc |
| 8.1–8.3 License | Đạt | `check` hợp nhất deny.toml + npm + TOML + gate model |
| 8.4 THIRD_PARTY_NOTICES tự sinh, kèm installer | Đạt | Mục tiêu chính của spec |
| 10 Test-first | Đạt | Fixture workspace + test check/coverage trước công cụ |
| 13 Quy trình | Đạt | Lệch notices chặn merge; lỗi sbom chặn publish |

## 2. Thiết kế
### 2.1 Vị trí mã
```
tools/notices/                  # Rust bin (không phân phối)
  src/main.rs        # subcommand: generate | check | coverage | validate
  src/sources/{cargo.rs,npm.rs,toml.rs,models.rs}
  src/model.rs       # Component chuẩn hóa
  src/policy.rs      # allowlist hợp nhất (đọc deny.toml [licenses], npm allowlist, TOML policy)
  src/render/{html.rs,txt.rs,md.rs,json.rs}   # template tĩnh, không JS
  src/cyclonedx.rs   # ghi CycloneDX 1.6 JSON + validate (jsonschema, schema vendored)
  schema/bom-1.6.schema.json (+ spdx.schema.json, jsf-0.82) — vendored, sha256 ghim
  tests/fixtures/mini-workspace/
third_party/THIRD_PARTY.toml    # khai báo tay (DLL, data, font, LUT, redistributable)
third_party/first_party.toml    # glob tệp của chính LiteRAW trong bundle
third_party/licenses/<SPDX>.txt # văn bản license (từ SPDX license-list-data, ghim phiên bản)
ui/src/lib/help/OpenSourceLicenses.svelte
```
### 2.2 Luồng
```mermaid
flowchart LR
  CL["Cargo.lock → cargo cyclonedx (json) + cargo about (license text/copyright)"] --> N
  PL["pnpm-lock.yaml → cyclonedx-npm (chỉ deps production của ui/)"] --> N
  TT["third_party/THIRD_PARTY.toml"] --> N
  ML["models/models.lock.json (ship:true)"] --> N
  N["tools/notices: chuẩn hóa + gộp purl + policy"] --> C{check}
  C -- lỗi --> F[fail CI]
  C -- ok --> G["render: THIRD_PARTY_NOTICES.md (repo), licenses/*.html|txt|json (bundle)"]
  B["bundle NSIS/portable"] --> CV["coverage: mọi tệp ↔ component/first-party, sha256"]
  G --> S["SBOM CycloneDX 1.6 (hashes từ bundle)"] --> V["validate schema"] --> R["đính release + R2 + SHA256SUMS"]
```
- Thứ tự trong `release.yml`: build (chưa đóng NSIS) → `notices generate` vào `src-tauri/licenses/` → `tauri build` (NSIS) → `coverage` trên bundle → SBOM với hash tệp **trước** ký Authenticode? Hash phải là tệp phân phối cuối → SBOM sinh **sau** ký Authenticode và trước minisign `.sig` (D02/D03); notices (không chứa hash) sinh trước đóng gói.
- Phân loại component: `rust-crate`, `npm`, `native-dll`, `data`, `font`, `ml-model`, `redistributable` (vcredist, WebView2 bootstrapper).
- Tất định: sắp xếp theo `(kind, name, version)`; JSON in bằng serializer ổn định; `SOURCE_DATE_EPOCH` = thời điểm commit tag.
### 2.3 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Công cụ Rust riêng gộp nguồn (chọn) | Một chỗ kiểm chính sách + tất định + chạy WSL/Windows |
| `cyclonedx-cli merge` (.NET) | Thêm runtime .NET vào CI, không kiểm policy/coverage → loại |
| Syft quét bundle | Không thấy license chính xác của crate tĩnh trong exe; dùng như kiểm chéo tùy chọn |
| SPDX thay CycloneDX | STD-B13 chọn CycloneDX; SPDX id vẫn dùng cho license |
| Notices chỉ sinh khi release (không commit) | Lệch phát hiện muộn → commit `.md` + drift check (DEC-149) |

## 3. Contracts
- `contracts/third-party.schema.json`, `contracts/THIRD_PARTY.example.toml`, `contracts/notices.schema.json`, `contracts/sbom-profile.md`, `contracts/sbom.workflow.yml`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (fixture) | Gộp nguồn, dev-dep excluded, policy fail 4 loại, schema TOML | TC-UNIT-SBOM-001…003 |
| Integration (Windows CI) | coverage bundle thật; nội dung notices; tất định 2 runner; drift PR; validate SBOM; release thử; nightly osv | TC-INT-SBOM-001…007 |
| E2E | Màn hình Giấy phép offline + tìm không dấu | TC-E2E-SBOM-001 |
| Perf | mở màn hình; thời gian job; kích thước | TC-PERF-SBOM-001, TC-PERF-SBOM-002 |
| Thủ công | Legal duyệt notices bản RC (LibRaw, model, font) | verification §3 |

## 5. Rollout
- S10 tuần 1: `tools/notices` + `THIRD_PARTY.toml` + drift check PR (warn 1 tuần → enforce).
- S10 tuần 2: job `sbom` trong `release.yml` trên tag RC; màn hình Giấy phép; Legal duyệt.
- GA: CHK-SEC-SBOM + CHK-LEG-LIC tick trong release checklist (01_RELEASE_PROCESS mục 9).

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| `cargo-cyclonedx` chưa hỗ trợ 1.6 đầy đủ | TB | Spike 0,5 ngày (T-D07-01); nếu thiếu, `tools/notices` tự ghi CycloneDX từ `cargo metadata` |
| Metadata license crate/npm sai | TB | `[[override]]` có lý do + reviewer; cảnh báo khi override hết hạn |
| Hash SBOM lệch tệp đã ký | TB | Sinh SBOM sau Authenticode (§2.2); test AC-D07-08 so hash bundle cuối |
| Notices quá lớn | Thấp | Văn bản license dùng chung theo SPDX id; nén LZMA của NSIS |
