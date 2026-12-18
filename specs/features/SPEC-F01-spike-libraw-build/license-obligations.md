---
id: LIC-F01
spec: SPEC-F01
status: Review
date: 2026-12-19
---
# Nghĩa vụ license LibRaw và phụ thuộc build (T-F01-08)

Nguồn đối chiếu: `third_party/libraw/{LICENSE.LGPL,LICENSE.CDDL,COPYRIGHT}` (tag `0.22.3`, commit `cf02d66eb5c19d4e46df7aee0582e47a4918509a`), `docs/13-open-source/01_OSS_CATALOG.md` §16, `docs/04-architecture/adr/ADR-011-libraw-build-route.md`.

> Đây là bản tóm tắt kỹ thuật cho Legal review, **không phải tư vấn pháp lý**. Theo quyết định chốt ngày 2026-12-17 (Q2, ADR-011), dự án chọn nhánh **LGPL-2.1**; Legal xác nhận bằng văn bản trước khi SPEC-P01 Approved / GA (hạng mục `V-Q2` trong `verification.md`).

## 1. Cấu hình build áp dụng (REQ-F01-08, ADR-011)
- **Route chính Windows:** Route B — CMake wrapper tự viết (`tools/libraw-cmake/CMakeLists.txt`, `sources.txt` gồm 79 file `src/**`), `BUILD_SHARED_LIBS=ON`.
- **Tính năng bật:** `USE_ZLIB=1`, `USE_JPEG=1` (`libjpeg-turbo`).
- **Tính năng tắt / loại trừ (Hiến chương 8.2):** **không** định nghĩa `USE_RAWSPEED`, `USE_DNGSDK`, `USE_GPLPACK2`, `USE_GPLPACK3` (demosaic packs GPL đã bị upstream gỡ — `README.demosaic-packs`), `USE_JASPER` (JPEG2000), OpenMP (tránh kéo `vcomp140.dll`). Các thư mục `RawSpeed*`, `GoPro` trong submodule không được biên dịch.
- **Hình thức link & đóng gói:**
  - Windows (mọi cấu hình): link **động** (`libraw.dll`), installer (SPEC-D01) đóng gói 3 DLL runtime: `libraw.dll`, `libz.dll`, `jpeg62.dll` (tổng ~2,03 MB theo `verification.md` §0b).
  - Linux dev (WSL): `.so` động (CMake) hoặc static (`cc`, chỉ dùng nội bộ, không phân phối).
  - Ghi chú route dự phòng A (`vcpkg`): kéo thêm `lcms2` (MIT) và `jasper` (JasPer-2.0) — tăng bề mặt license nên không chọn làm route chính.

## 2. Checklist nghĩa vụ LGPL-2.1 (nhánh đã chọn — Q2)
- [ ] **DLL thay được / cho phép relink (LGPL-2.1 §6):** phân phối `libraw.dll` riêng biệt (link động), không link tĩnh vào binary sản phẩm; người dùng có thể thay thế `libraw.dll` bằng bản tương thích ABI.
- [ ] **Điều khoản EULA (LGPL-2.1 §6):** EULA không được cấm người dùng reverse engineering trong phạm vi gỡ lỗi khi thay thế/relink thư viện LGPL.
- [ ] **Notice & văn bản license (LGPL-2.1 §4, §6, Hiến chương 8.4):** đưa thông báo bản quyền LibRaw (`© 2008-2026 LibRaw LLC`) và toàn văn `LICENSE.LGPL` vào `THIRD_PARTY_NOTICES` kèm installer.
- [ ] **Cung cấp mã nguồn hoặc written offer (LGPL-2.1 §6a/6b):** cung cấp mã nguồn LibRaw đúng tag `0.22.3` (commit `cf02d66e…`), script build (`tools/libraw-cmake/`) và mọi bản vá trong `third_party/patches/` (hiện chưa có bản vá), qua liên kết tải nguồn cùng bản phát hành hoặc written offer hiệu lực ≥ 3 năm.
- [ ] **Phạm vi copyleft:** mã nguồn riêng của LiteRAW Studio không bị buộc mở mã khi chỉ link động tới `libraw.dll`.

## 3. Checklist nghĩa vụ CDDL-1.0 (phương án thay thế để Legal đối chiếu)
- [ ] **Notice & giữ nguyên license (CDDL-1.0 §3.5):** giữ nguyên thông báo bản quyền và đính kèm toàn văn `LICENSE.CDDL` trong `THIRD_PARTY_NOTICES`.
- [ ] **Công bố mã nguồn file CDDL đã sửa (CDDL-1.0 §3.1, §3.2):** file-level copyleft — nếu sửa bất kỳ file nguồn nào của LibRaw (ví dụ qua `third_party/patches/`), phải công bố nguồn các file đã sửa dưới CDDL-1.0; phần mã riêng của LiteRAW Studio không bị ảnh hưởng.
- [ ] **Lưu ý pháp lý:** CDDL-1.0 không có yêu cầu reverse-engineering như LGPL-2.1 §6 nhưng có điều khoản patent termination (CDDL-1.0 §6.2) — để Legal đối chiếu nếu muốn đổi nhánh.

## 4. Xác minh license phụ thuộc build-time & runtime (đề xuất BOM)
| Thành phần | Vai trò | License đã xác minh | Phân phối kèm app? | Trạng thái BOM (§16) | Ghi chú |
|---|---|---|---|---|---|
| LibRaw 0.22.3 | Giải mã RAW | LGPL-2.1 **hoặc** CDDL-1.0 | Có (`libraw.dll`) | Có (BOM #1) | Link động; chọn LGPL-2.1 (Q2) |
| zlib | DNG deflate | Zlib | Có (`libz.dll`) | Gián tiếp (BOM #1) | Kèm notice trong `THIRD_PARTY_NOTICES` |
| libjpeg-turbo | DNG lossy JPEG | IJG / BSD-3-Clause / Zlib | Có (`jpeg62.dll`) | Có (BOM #5) | Kèm notice trong `THIRD_PARTY_NOTICES` |
| `bindgen` 0.72 | Sinh FFI bindings | BSD-3-Clause | Không (build-dep) | Có (BOM #22) | Chỉ bật qua feature `regen-bindings` (dev/CI-only) |
| `cc` 1.x | Biên dịch C/C++ | MIT OR Apache-2.0 | Không (build-dep) | Đề xuất ghi chú BOM #22 | Chỉ dùng cho build Linux dev/nội bộ |
| CMake | Công cụ build | BSD-3-Clause | Không (build tool) | Có (BOM #22) | Công cụ CI/dev, không đóng gói |
| CMake wrapper (`tools/libraw-cmake/`) | Script build LibRaw | Nội bộ repo (tự viết) | Không (build script) | Có (BOM #22) | Không dùng `LibRaw-cmake` bên thứ ba |
| vcpkg | Quản lý gói CI | MIT | Không (CI tool) | Có (BOM #22) | Tải zlib/libjpeg-turbo và route A dự phòng |
| `blake3`, `sha2`, `serde`, `serde_json` | Example/test spike | CC0-1.0 OR Apache-2.0; MIT OR Apache-2.0 | Không (dev-dep) | Có (BOM #16 / workspace) | Chỉ dùng trong example/test |

- Kiểm tra tự động: `cargo deny check` với `deny.toml` hiện hành **đạt** (không có GPL/AGPL trong cây phụ thuộc).

## 5. Xác nhận Legal (chờ ký — Q2 / V-Q2)
- Trạng thái: **Chờ Legal đọc và xác nhận** (nhánh LGPL-2.1, điều khoản EULA, và nội dung `THIRD_PARTY_NOTICES` cho installer SPEC-D01).
- Legal: ___  Ngày: ___  Ghi chú: ___
