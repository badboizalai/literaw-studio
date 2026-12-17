# 01 — Giấy phép bên thứ ba
- **Mục đích**: Kiểm kê license phụ thuộc, nghĩa vụ tuân thủ, chính sách `cargo-deny`.
- **Chủ sở hữu**: Tech Lead + Legal (tư vấn). **Trạng thái**: Draft — **toàn bộ bảng cần luật sư/chuyên gia IP xác minh trước 1.0**.
- **Liên kết**: `04_IP_CLEAN_ROOM_POLICY.md`, `../09-devops/01_CI_CD.md`, `../09-devops/02_PACKAGING_WINDOWS.md`

## 1. Bảng phụ thuộc chính
| Thành phần | License | Cách dùng | Nghĩa vụ chính | Rủi ro |
|---|---|---|---|---|
| **LibRaw** | LGPL-2.1 **hoặc** CDDL-1.0 (chọn một) | **DLL động** (`libraw.dll`) | Giữ liên kết động; kèm văn bản license + thông báo bản quyền; cung cấp nguồn LibRaw (hoặc offer) & cách thay DLL; không cấm reverse-engineer để sửa lỗi liên kết trong EULA (phần LGPL); không dùng demosaic pack GPL2/GPL3 | Thấp nếu tuân thủ; **không build static** |
| lensfun (thư viện) | LGPL-3.0 | DLL động hoặc đọc DB | như trên (LGPL-3 thêm điều khoản installation info) | Trung bình — có thể thay bằng tự parse DB |
| lensfun DB | CC-BY-SA 3.0 | Dữ liệu đi kèm | Ghi công; phần DB sửa đổi phải chia sẻ cùng giấy phép (tách file DB, không trộn vào mã) | Thấp–TB |
| ONNX Runtime | MIT | DLL | Kèm thông báo MIT | Thấp |
| DirectML | MIT (mã) / redistributable theo điều khoản Microsoft | `DirectML.dll` | **Kiểm tra điều khoản tái phân phối của Microsoft** | TB |
| Tauri / wry / tao | MIT hoặc Apache-2.0 | Framework | Kèm thông báo | Thấp |
| wgpu / naga | MIT hoặc Apache-2.0 | GPU | Kèm thông báo | Thấp |
| Svelte, Vite, Paraglide/i18next | MIT | UI | Kèm thông báo | Thấp |
| rawler (dự phòng) | LGPL-2.1 | Thư viện Rust (static!) | **Linking tĩnh Rust với LGPL gây khó tuân thủ** → chỉ dùng làm dev/test hoặc tách thành DLL | Cao nếu dùng phát hành |
| exiv2 | GPL-2.0+ | **Cấm** link vào bản phát hành | Dùng `kamadak-exif` (BSD-2) thay thế | **Cấm** |
| kamadak-exif | BSD-2-Clause | Metadata | Thông báo | Thấp |
| turbojpeg/libjpeg-turbo | BSD/IJG/Zlib | JPEG | Thông báo | Thấp |
| libheif | LGPL-3.0 | HEIF | Động; **bộ giải mã HEVC (libde265 LGPL; x265 GPL)** + **bằng sáng chế HEVC** — cần xem xét | TB–Cao (patent) |
| SQLite (rusqlite) | Public domain / MIT | Cache | — | Thấp |
| sentry-rust | MIT | Crash | Thông báo | Thấp |
| tracing, serde, tokio… | MIT/Apache-2.0 | Rust | Thông báo (tự động bằng `cargo-about`) | Thấp |
| ed25519-dalek | BSD-3 | License | Thông báo | Thấp |
| Font UI (ví dụ Be Vietnam Pro, Inter, Noto Sans) | SIL OFL 1.1 | UI | Kèm OFL, không bán font riêng lẻ | Thấp |

## 2. Model AI
| Model | License (cần xác minh từng bản) | Dùng thương mại | Quyết định |
|---|---|---|---|
| MediaPipe Face Landmarker / Face Mesh | Apache-2.0 (mã & model task) | Có | Cho phép; lưu ý model card |
| BiSeNet face parsing (CelebAMask-HQ) | Mã BiSeNet nhiều repo MIT; **trọng số huấn luyện trên CelebAMask-HQ — dataset CelebA/CelebAMask-HQ chỉ cho nghiên cứu phi thương mại** | **Không rõ/Có khả năng không** | **Cấm dùng trọng số công khai; huấn luyện lại trên dataset có license thương mại hoặc tự thu thập có đồng ý** — BLK |
| LaMa | Apache-2.0 (mã + big-lama) | Có | Cho phép; xác minh dataset huấn luyện (Places) — **cần xác minh** |
| Segment Anything / MobileSAM | Apache-2.0 | Có | Cho phép |
| Sky/subject segmentation (ví dụ U²-Net) | Apache-2.0 | Có | Cho phép; kiểm tra bản trọng số cụ thể |
| AI denoise (NAFNet/Restormer…) | MIT/Apache (mã); trọng số tuỳ dataset | Tuỳ | Từng model phải qua checklist bên dưới |
| Model từ Hugging Face không rõ license | — | — | **Cấm** |

Checklist chấp nhận model (bắt buộc, ghi vào `models.lock.json`): (1) license mã; (2) license trọng số; (3) license dataset huấn luyện; (4) điều khoản thương mại; (5) SHA256 + nguồn; (6) người duyệt + ngày. Model "non-commercial / research-only / CC-BY-NC / OpenRAIL có hạn chế mục đích" = **bị cấm**.

## 3. Danh sách CẤM
| Mục | Lý do |
|---|---|
| **RapidRAW (AGPL-3.0)** — copy mã, shader, preset, UI | AGPL buộc mở toàn bộ mã khi phân phối; chỉ tham khảo kiến trúc ở mức ý tưởng, theo `04_IP_CLEAN_ROOM_POLICY.md` |
| darktable (GPL-3.0), RawTherapee (GPL-3.0), digiKam | GPL lây nhiễm; không copy mã/preset/LUT |
| Mã GPL/AGPL nói chung, exiv2 (GPL) | Không tương thích bán mã đóng |
| Demosaic GPL packs của LibRaw | Lây GPL |
| Model/dataset phi thương mại (CC-BY-NC, research-only) | Vi phạm điều khoản |
| Preset/LUT/profile lấy từ Adobe, VSCO, Fujifilm, Capture One, Lightroom marketplace | Quyền tác giả; xem chính sách IP |
| Adobe DCP/camera profile của Adobe | Giấy phép riêng; dùng ma trận từ LibRaw/DNG hoặc tự tạo profile |
| Plugin/crack/keygen | Vi phạm pháp luật |

## 4. Cấu hình `cargo-deny`
```toml
# deny.toml
[graph]
targets = ["x86_64-pc-windows-msvc"]
all-features = true

[advisories]
version = 2
yanked = "deny"
ignore = []                      # mỗi mục ignore phải có lý do + ngày hết hạn trong PR

[licenses]
version = 2
confidence-threshold = 0.9
allow = [
  "MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause",
  "ISC", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "CC0-1.0", "MPL-2.0", "0BSD",
  "BSL-1.0", "OpenSSL", "Unlicense",
]
exceptions = [
  # LGPL chỉ được phép khi link động / tách DLL; mỗi ngoại lệ phải có ADR
  { allow = ["LGPL-2.1"], crate = "libraw-sys" },
]
# Không có GPL, AGPL, SSPL, CC-BY-NC, "non-commercial" trong allow => bị từ chối

[bans]
multiple-versions = "warn"
wildcards = "deny"
deny = [
  { crate = "openssl-sys" },       # ưu tiên rustls
  { crate = "exiv2" },
  { crate = "rapidraw" },
]

[sources]
unknown-registry = "deny"
unknown-git = "deny"
allow-registry = ["https://github.com/rust-lang/crates.io-index"]
```
Phần C/C++/JS/dữ liệu ngoài cargo: quản lý bằng `THIRD_PARTY.toml` thủ công + `license-checker` (npm) với `--onlyAllow "MIT;Apache-2.0;BSD-2-Clause;BSD-3-Clause;ISC;0BSD;CC0-1.0;OFL-1.1"`; model qua `models.lock.json` (CI kiểm có trường license hợp lệ).

## 5. Tạo thông báo (NOTICE)
`tools/notices` (Rust) gộp Cargo/npm/`THIRD_PARTY.toml`/`models.lock.json` → `THIRD_PARTY_NOTICES.md` ở gốc (sinh + kiểm drift), `licenses/` html/txt/json trong installer, SBOM CycloneDX 1.6 JSON tất định (DEC-149) (xem `02_PACKAGING_WINDOWS.md`) và hiển thị trong app: Trợ giúp → Giấy phép mã nguồn mở. Kèm văn bản LGPL-2.1/CDDL, link nguồn LibRaw đúng phiên bản, hướng dẫn thay `libraw.dll`.

## 6. Việc cần làm
- [ ] Luật sư xác nhận lựa chọn LGPL-2.1 vs CDDL cho LibRaw và nội dung EULA không xung đột (đặc biệt điều khoản cấm reverse engineering).
- [ ] Xác minh điều khoản tái phân phối DirectML/ONNX Runtime.
- [ ] Xác minh license trọng số/dataset từng model; thay BiSeNet.
- [ ] Xem xét bằng sáng chế HEVC/HEIC (hoặc dùng API Windows HEIF extension thay vì bundle).
- [ ] Đưa `cargo deny` vào gate PR (đã có, `01_CI_CD.md`).
