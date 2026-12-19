---
id: PLAN-F01
spec: SPEC-F01
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F01 (Spike LibRaw build)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline | ✔ | Không mạng lúc chạy; mạng chỉ ở CI để tải nguồn/vcpkg |
| 2 Không phá hủy | ✔ | `decode_report` chỉ đọc file (open_buffer từ bản đọc vào RAM) |
| 3 Hiệu năng | ✔ | Đo tham khảo `unpack`; ngân sách thật ở P01 |
| 4 Màu | n/a | Chưa demosaic/màu |
| 8 License | ✔ (cần Legal) | DLL động, không GPL; liệt kê nghĩa vụ LGPL/CDDL (REQ-F01-08) |
| 9 Clean-room | ✔ | Không đọc mã darktable/RawTherapee/RapidRAW; chỉ LibRaw docs + header |
| 10 Test-first | ✔ | Schema báo cáo + tool so sánh viết trước khi chạy matrix |
| 12 Bảo mật | ✔ | Không panic xuyên FFI; file hỏng → lỗi (REQ-F01-07); `// SAFETY:` cho mọi `unsafe` |
| 13 Quy trình | ✔ | Spike có nhãn, time-box, nằm trong `spikes/` trên `main` (CHG-014) |

## 2. Thiết kế thí nghiệm (experiment design)
### 2.1 Biến độc lập (route)
| Route | Mô tả | Nền tảng | Ghi chú |
|---|---|---|---|
| **A — vcpkg** | `vcpkg install libraw[core]:x64-windows` (dynamic CRT, DLL), cache `x-gha` | Windows CI | vcpkg có sẵn trên runner (`VCPKG_INSTALLATION_ROOT`); phiên bản LibRaw do baseline vcpkg quyết → ghim `builtin-baseline` trong `vcpkg.json` |
| **B — CMake từ submodule** | `third_party/libraw` (tag ghim) + wrapper CMake (LibRaw upstream không kèm CMakeLists chính thức → dùng LibRaw-cmake hoặc CMakeLists tự viết tối thiểu) | Windows CI + Linux | Phải xác minh license/bảo trì wrapper (Q7); CMakeLists tự viết là phương án sạch nhất |
| **C — `cc` trong build.rs** | `build.rs` biên dịch danh sách nguồn LibRaw (C++), sinh DLL? → `cc` chỉ tạo **static lib**; để có DLL cần bước link riêng (cl `/LD` hoặc `cdylib` shim crate) | Windows CI + Linux | Kiểm khả năng thỏa "DLL động" (LGPL) — nếu chỉ static được, route C chỉ dùng cho Linux dev |
| **D — cargo-xwin** | WSL → `x86_64-pc-windows-msvc`: (D1) build nguồn bằng clang-cl qua `cc`; (D2) link `LIBRAW_PREBUILT` | WSL | Chỉ dev/smoke; không phát hành (ADR-009) |
| **L — Linux** | (L1) submodule qua B hoặc C; (L2) `libraw-dev` hệ thống (`LIBRAW_NO_VENDOR=1`) | WSL + ubuntu-latest | L1 bắt buộc cho so sánh; L2 tiện dev |

### 2.2 Biến kiểm soát
- Một phiên bản LibRaw (tag + SHA) cho mọi route; cờ: `LIBRAW_NODLL` không đặt (Windows DLL), `USE_ZLIB=1`, `USE_JPEG=1` (libjpeg-turbo), `USE_JASPER` tắt, `USE_X3FTOOLS`/`USE_6BY9RPI` theo mặc định upstream (ghi nhận), OpenMP **tắt** (Q5).
- Cùng bộ file mẫu, cùng example `decode_report`, cùng compiler profile `release`.
- Ghi nhận: image runner (`ImageOS`, `ImageVersion`), MSVC version (`cl` banner), Windows SDK, CMake, vcpkg commit, Rust toolchain.

### 2.3 Biến phụ thuộc (metric)
| ID | Metric | Đơn vị | Cách đo |
|---|---|---|---|
| M1 | Build thành công | bool | exit code |
| M2 | Thời gian build lạnh / ấm | phút | timestamps step Actions |
| M3 | Kích thước DLL + `.lib` + DLL phụ thuộc | MB | `Get-Item` |
| M4 | Export đủ `libraw_*` cần | bool / số | `dumpbin /exports` đối chiếu allowlist |
| M5 | Giải mã 5/5 file | n/5 | JSON `status` |
| M6 | Nhất quán Win↔Linux | số trường khác | `compare-decode-report` |
| M7 | `open_buffer`, `unpack` median/p95 (10 lần) | ms | `Instant` |
| M8 | Peak RAM | MB | PeakWorkingSet / `time -v` |
| M9 | Bước thủ công cần cho dev | số bước | đếm khi làm theo doc |
| M10 | Tuân thủ license (DLL, không GPL, nguồn cung cấp được) | đạt/không | checklist Legal |

### 2.4 Lịch time-box 3 ngày
| Ngày | Sáng | Chiều | Kết quả cuối ngày |
|---|---|---|---|
| D1 (D3 S0) | T-F01-01 bộ mẫu + MANIFEST; T-F01-02 workflow route A chạy | T-F01-03 route B/C Linux trên WSL; T-F01-06 tool so sánh + schema | Artifact A (hoặc log lỗi); `literaw-raw-sys` build trên WSL |
| D2 (D4 S0) | T-F01-04 build.rs đa nguồn (`LIBRAW_DIR`/`LIBRAW_PREBUILT`/vendored/system) + bindgen | T-F01-03 route B/C trên Windows CI; T-F01-05 example `decode_report` | JSON báo cáo Win + Linux cho 5 file |
| D3 (D5 S0) | T-F01-07 xwin probe; chạy lại matrix lạnh/ấm đo M2 | T-F01-08 license checklist; T-F01-09 ma trận + ADR nháp + báo cáo | Quyết định Go/No-Go, ADR-011 (đề xuất) |
| (D6 dự phòng) | Review với TL/Legal | Cập nhật RISK-001, kế hoạch IMP-RAW-001 | — |
Quy tắc time-box: hết D3 mà route chưa chạy → ghi "không kết luận được trong time-box" (điểm 0 cột tương ứng), không gia hạn quá 1 ngày nếu không có PM duyệt.

### 2.5 Thiết kế `literaw-raw-sys` (tối thiểu cho spike; chi tiết `contracts/raw-sys-build.md`)
```mermaid
flowchart TD
  B[build.rs] -->|1. LIBRAW_PREBUILT set?| P[link prebuilt dir: lib/ + include/ + bin/]
  B -->|2. LIBRAW_DIR set? (CI vcpkg/CMake)| D[link dir]
  B -->|3. LIBRAW_NO_VENDOR=1?| S[pkg-config libraw (Linux)]
  B -->|4. default| V[vendored: third_party/libraw → route B hoặc C]
  P & D & S & V --> BG[bindgen allowlist → OUT_DIR/bindings.rs hoặc src/bindings/<target>.rs (Q4)]
  BG --> L[cargo:rustc-link-lib=dylib=<tên DLL thực tế>]
```
- Example `decode_report`: đọc file → `libraw_init(0)` → `libraw_open_buffer` → `libraw_unpack` → đọc `rawdata` (Bayer `raw_image` u16 / X-Trans tương tự; nếu `color4_image`/`color3_image` ghi loại) → blake3 vùng `raw_width×raw_height` → metadata → `libraw_recycle`/`libraw_close`. Mỗi lời gọi kiểm mã trả về; không `unwrap`.
- Windows: tests/example cần DLL trên `PATH` → script `tools/ci/with-libraw-path.ps1`; build.rs **không** copy DLL vào `target/` (không tin cậy).

### 2.6 Ma trận quyết định
Điểm 1–5 mỗi tiêu chí × trọng số; tiêu chí **Gate** không đạt = loại route bất kể điểm.
| Tiêu chí | Trọng số | Gate? | A vcpkg | B CMake submodule | C cc build.rs | Ghi chú đo |
|---|---|---|---|---|---|---|
| Build Windows DLL thành công, tái lập (2 lần giống hash DLL hoặc giống export) | 20 | ✔ | … | … | … | M1, M4 |
| Nhất quán Win↔Linux (0 khác biệt) | 20 | ✔ | … | … | … | M6 (Linux dùng submodule cùng tag) |
| Tuân thủ license (DLL, không GPL, nguồn LibRaw cung cấp được) | 15 | ✔ | … | … | … | M10 |
| Thời gian build (lạnh ≤ 15', ấm ≤ 2') | 10 | ✔ (ấm) | … | … | … | M2 |
| Kiểm soát phiên bản LibRaw (ghim tag/SHA, vá cục bộ `third_party/patches`) | 10 | | … | … | … | vcpkg phụ thuộc baseline |
| Trải nghiệm dev WSL (số bước thủ công, thời gian) | 10 | | … | … | … | M9 |
| Hỗ trợ cargo-xwin (D1/D2) | 5 | | … | … | … | M-xwin |
| Bảo trì/cập nhật LibRaw theo quý (RISK-015) | 10 | | … | … | … | |
| **Tổng (max 500)** | 100 | | … | … | … | |
**Quy tắc quyết định:** chọn route Windows có tổng cao nhất trong các route qua mọi Gate; route Linux dev = submodule cùng nguồn với route Windows nếu khả thi. **Go** = ≥ 1 route qua mọi Gate. **No-Go** → REQ-F01-10 (dự phòng rawler, cập nhật RISK-001 lên "kích hoạt").

### 2.7 OSS sử dụng (đối chiếu BOM §16 và OSS catalog)
| Thành phần | Vai trò | License | Trong BOM? | Ghi chú |
|---|---|---|---|---|
| LibRaw | Giải mã RAW | LGPL-2.1 **hoặc** CDDL-1.0 ✔ | ✔ BOM #1 | DLL động; không demosaic GPL |
| zlib | DNG deflate | Zlib | gián tiếp | dependency LibRaw |
| libjpeg-turbo | DNG lossy JPEG | BSD/IJG/Zlib ✔ | ✔ (#5 qua turbojpeg) | dependency LibRaw |
| vcpkg | Route A | MIT **?** | ✘ (CI tool) | license gate dev-only (Q7) |
| CMake | Route B | BSD-3-Clause **?** | ✘ (build tool) | không phân phối |
| LibRaw-cmake (nếu dùng) | Route B | **?** chưa xác minh | ✘ | ưu tiên CMakeLists tự viết |
| `bindgen` | FFI | BSD-3-Clause **?** | ✘ | build-dep; license gate |
| `cc` | Route C / D1 | MIT OR Apache-2.0 **?** | ✘ | build-dep |
| `blake3` | Hash mosaic | CC0-1.0 OR Apache-2.0 **?** | (workspace dep 01_REPO_STRUCTURE) | |
| `serde`/`serde_json` | JSON report | MIT OR Apache-2.0 ✔ | ✔ #16 | |
| cargo-xwin | Route D | MIT ✔ | ✔ catalog §14 | MSVC SDK theo điều khoản Microsoft |
| raw.pixls.us `data-unique` | Mẫu RAW | CC0 1.0 ✔² | ✔ #18 | ghi nguồn từng file |
(**?** = chưa xác minh trong catalog; T-F01-08 xác minh trước khi đề xuất vào BOM.)

## 3. Contracts
- `contracts/ci/spike-libraw.yml` — workflow (matrix route, job Linux, job compare).
- `contracts/raw-sys-build.md` — hợp đồng build.rs/env/feature/allowlist.
- `contracts/decode-report.schema.json` — JSON Schema báo cáo giải mã.
- IPC/WGSL/i18n: không.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | `compare-decode-report`: 2 JSON giống → 0 diff; khác 1 trường → báo đúng trường; schema validate | TC-UNIT-SPKRAW-001 |
| Integration | build route A/B/C; WSL build; dependents/exports; 5 file Win+Linux; file hỏng; xwin | TC-INT-SPKRAW-001…009 |
| Perf | thời gian build lạnh/ấm, build WSL, `unpack`, RAM | TC-PERF-SPKRAW-001…003 |
| Golden | n/a (chưa có ảnh xử lý) — mosaic hash đóng vai "golden" thô | (TC-INT-SPKRAW-006) |
| E2E | n/a | — |

## 5. Rollout (đầu ra spike)
- **Không merge** nhánh spike. Đầu ra được đưa vào `main` qua PR tài liệu: `specs/features/SPEC-F01-*/verification.md` (kết quả), `docs/04-architecture/adr/ADR-011-…` (đề xuất, status `proposed`), cập nhật `05_RISK_BLOCKER_REGISTER.md` (RISK-001).
- Mã spike (build.rs, workflow) là **tham chiếu** cho SPEC-P01/IMP-RAW-001; được viết lại/cherry-pick có review trong task của P01 (không copy nguyên trạng không review).
- Artifact `libraw-win-x64-<route>` giữ 30 ngày để dev dùng `LIBRAW_PREBUILT`.

## 6. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| vcpkg port tạo DLL tên khác (`raw.dll`/`raw_r.dll`) hoặc kéo dependency thừa | Ghi tên thực tế vào `build-info.json`; build.rs nhận tên qua `LIBRAW_LINK_NAME` |
| libclang không có trên runner Windows | Kiểm `C:\Program Files\LLVM`; nếu thiếu, cài qua `choco`/action hoặc dùng bindings sinh sẵn (Q4) |
| `cc` không tạo DLL (route C) | Chấp nhận C chỉ cho Linux dev; Windows dùng A/B |
| Khác biệt Win↔Linux do cờ biên dịch | So sánh `build-info.json`; dùng cùng define; ghi defect `XPLAT_MISMATCH` |
| Thiếu mẫu CR3/X-Trans CC0 | Thay bằng mẫu khác hãng cùng loại; ghi rõ; bổ sung ở IMP-FND-005 |
| Time-box vượt | Quy tắc §2.4; PM duyệt gia hạn ≤ 1 ngày |
