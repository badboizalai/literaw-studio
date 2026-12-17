# Hồ sơ SBOM của LiteRAW — CycloneDX 1.6 JSON (SPEC-D07, DEC-149)

## 1. Tệp & vị trí
- Tên: `literaw-studio-<version>-windows-x64.cdx.json` + `.sha256`; dòng tương ứng trong `SHA256SUMS.txt`.
- Đính: GitHub Release (cùng installer), R2 `literaw-releases-<env>/<channel>/v<version>/` (SPEC-D05).
- Schema: `tools/notices/schema/bom-1.6.schema.json` (vendored từ CycloneDX/specification, ghim sha256 trong `tools/notices/schema/SHA256SUMS`).

## 2. Trường bắt buộc
| Trường | Giá trị |
|---|---|
| `bomFormat` / `specVersion` | `CycloneDX` / `1.6` |
| `serialNumber` | `urn:uuid:` + UUIDv5(namespace `6f1c7a52-…` cố định của dự án, `literaw-studio@<version>`) |
| `version` | 1 (tăng nếu phát hành lại SBOM cùng version) |
| `metadata.timestamp` | từ `SOURCE_DATE_EPOCH` (thời điểm commit tag) |
| `metadata.component` | `{type: application, name: "LiteRAW Studio", version, purl: "pkg:generic/literaw-studio@<version>", hashes: [SHA-256 của *-setup.exe đã ký Authenticode]}` |
| `metadata.tools.components` | `tools/notices@<ver>`, `cargo-cyclonedx@<ver>`, `cyclonedx-npm@<ver>` |
| `components[]` | mỗi thành phần phân phối; `scope: required`; dev/build → `scope: excluded` |
| `dependencies[]` | đồ thị Rust (từ `cargo metadata`) + npm production |

## 3. Ánh xạ nguồn → component
| Nguồn | `type` | purl | licenses | hashes |
|---|---|---|---|---|
| Crate Rust (liên kết tĩnh vào exe) | `library` | `pkg:cargo/<name>@<ver>` | `expression` từ crate (hoặc `[[override]]`) | — (nằm trong exe; hash ở `metadata.component`) |
| npm (bundle vào webview) | `library` | `pkg:npm/<name>@<ver>` | từ package.json/lockfile | — |
| DLL/redistributable (`THIRD_PARTY.toml`) | `library` | theo mục TOML | `spdx` (+ `chosen` vào `properties`) | SHA-256 mỗi tệp |
| Dữ liệu/font/LUT | `data` / `file` | `pkg:generic/...` | `spdx` | SHA-256 mỗi tệp (data glob: hash từng tệp hoặc hash cây có ghi chú) |
| Model AI (`models.lock.json`, `ship:true`) | `machine-learning-model` | `pkg:generic/<id>@<ver>` | `licenses[]` = weights; `properties`: `literaw:license.code`, `literaw:license.dataset`, `literaw:gate.verdict` | SHA-256 từ lock (model tải lười: `properties.literaw:delivery = lazy-cdn`) |

## 4. Quy tắc tất định & riêng tư
- Sắp xếp `components` theo `(type, purl|name, version)`; `dependencies` theo `ref`; khóa JSON theo thứ tự cố định của serializer.
- Không đường dẫn tuyệt đối, tên runner, biến môi trường, URL nội bộ; `bom-ref` = purl hoặc `<kind>:<name>@<version>`.
- Hai lần chạy cùng input + `SOURCE_DATE_EPOCH` → byte giống nhau (AC-D07-06).
