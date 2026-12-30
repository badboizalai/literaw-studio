# Hồ sơ SBOM của LiteRAW — CycloneDX 1.6 JSON (SPEC-D07, DEC-149)

## 1. Tệp & vị trí
- `literaw-studio-<version>-windows-x64.cdx.json` và `<cùng-tên>.sha256`; thêm digest SBOM vào `SHA256SUMS.txt`.
- Đính cùng installer/portable và gói mã nguồn tương ứng LibRaw tại GitHub Release và R2 `literaw-releases-<env>/<channel>/v<version>/` (D05). D07 dùng checksum cho SBOM trong v1; chữ ký riêng hoãn sau v1.
- Vendor [schema CycloneDX 1.6](https://cyclonedx.org/schema/bom-1.6.schema.json) và các schema tham chiếu vào `tools/notices/schema/`. Ghim SHA-256 của chúng trong `tools/notices/schema/SHA256SUMS` và validate offline.

## 2. Trường bắt buộc
| Trường | Giá trị |
|---|---|
| `bomFormat` / `specVersion` | `CycloneDX` / `1.6` |
| `serialNumber` | `urn:uuid:` + UUIDv5 theo namespace URL và tên `https://literaw.example/sbom/windows-x64/<version>`, chuỗi định danh cố định độc lập với hostname triển khai |
| `version` | 1 cho BOM phát hành lần đầu của phiên bản |
| `metadata.timestamp` | UTC từ `SOURCE_DATE_EPOCH` (thời điểm commit mà tag trỏ tới) |
| `metadata.component` | `type: application`, `name: "LiteRAW Studio"`, `version`, `purl` và `bom-ref` là `pkg:generic/literaw-studio@<version>`; hash SHA-256 của `literaw-studio.exe` trong payload cuối |
| `metadata.tools.components` | `notices`, `cargo-about`, `cargo`, `pnpm` cùng phiên bản đã ghim |
| `components[]` | Cargo/npm/native/data/font/model, với `scope: required` khi phân phối và `scope: excluded` cho Cargo/npm chỉ build/dev; tệp artefact phát hành cuối cũng xuất hiện theo quy tắc §3 |
| `dependencies[]` | Đồ thị Cargo và pnpm, phần tử gốc theo `metadata.component.bom-ref`; mỗi `ref`/`dependsOn` trỏ tới `bom-ref` có thật |

## 3. Ánh xạ nguồn → component
| Nguồn | `type` | purl | License và hash |
|---|---|---|---|
| Crate Rust | `library` | `pkg:cargo/<name>@<ver>` | Biểu thức SPDX từ metadata/ngoại lệ có bằng chứng; byte liên kết tĩnh thuộc exe |
| Gói npm | `library` | purl npm chuẩn, kể cả package scope | Biểu thức từ metadata đã cài theo pnpm lock hoặc override đã duyệt; byte mã nhúng thuộc artefact UI |
| DLL/redistributable | `library` | theo TOML nếu có | `spdx`; nhánh `chosen` ở `properties` và văn bản nhánh đã chọn trong notices |
| Dữ liệu/font/LUT/asset | `data` hoặc `file` | theo TOML nếu có | `spdx`, kèm attribution và văn bản phù hợp |
| Model qua gate release (`ship: true`) | `machine-learning-model` | `pkg:generic/<id>@<ver>` | License weights từ `licenses.weights.id`; `properties` gồm `literaw:license.code`, `literaw:license.dataset`, `literaw:gate.verdict` theo lock |

- Với component có tệp nhị phân riêng, ghi mỗi tệp dưới `components[]` con kiểu `file`, có `hashes: [{ "alg": "SHA-256", "content": "<hex>" }]` và tên theo đường dẫn tương đối trong payload. File chỉ tải từ CDN có `literaw:delivery=lazy-cdn` và hash từ lock. Với các biến thể có cùng đường dẫn, gộp tệp nếu byte giống nhau; nếu khác, ghi riêng theo biến thể với `bom-ref` duy nhất. Ghi bản thân NSIS/portable cuối và uninstaller nếu có bằng component kiểu `file`, cùng SHA-256.
- Kiểm SPDX theo chính sách từng nguồn; biểu thức SPDX ghi qua `licenses[].expression`. Văn bản theo nhánh đã chọn, giữ văn bản/copyright theo gói khi khác nhau. `LicenseRef-*` phải trỏ được tới điều khoản thật đã duyệt; SBOM dùng `license.name` và văn bản tương ứng.
- Dedupe cùng purl, giữ hợp các cạnh phụ thuộc và chọn scope required nếu bất kỳ nhánh phát hành nào sử dụng. Trùng danh tính với hash hoặc metadata mâu thuẫn ngoài các biến thể đã khai báo thì chặn sinh artefact.

## 4. Quy tắc tất định & riêng tư
- Sắp xếp component theo `(type, purl hoặc name, version, bom-ref)`; sắp xếp dependency theo `ref`, danh sách `dependsOn` theo `bom-ref` và các tệp theo đường dẫn. Dùng serializer ổn định.
- `bom-ref` là purl khi có, hoặc định danh từ kiểu, tên, phiên bản và đường dẫn/biến thể nếu là tệp. Cấm đường dẫn tuyệt đối, tên runner, biến môi trường và URL nội bộ.
- So byte SBOM/notices từ cùng đầu vào, phiên bản công cụ, artefact và `SOURCE_DATE_EPOCH`; hai build ký độc lập có thể cho byte khác nhau. Bản Markdown ở gốc độc lập với thời điểm, tag và hash artefact.
