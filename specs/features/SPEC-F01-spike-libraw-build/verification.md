---
id: VER-F01
spec: SPEC-F01
status: Draft
date: 2026-12-16
---
# Báo cáo kiểm chứng — SPEC-F01 (Spike LibRaw build)

> **Cập nhật 2026-12-16 — đã chạy Windows trên GitHub Actions** (`windows-latest` = image `win25-vs2026`, MSVC 14.52, run `49886965805` nhánh `spike/f01-libraw`). Kết quả Windows ở §0b; các ô "chưa chạy" bên dưới thuộc bản Linux ban đầu và được thay bằng §0b khi có mâu thuẫn.
> Số đo Linux đo trên container ghi ở §2.1; thời gian dao động ~±10% (Linux) và tới ~±40% giữa các lần chạy runner Windows dùng chung.

## 0b. Kết quả Windows (run 49886965805; số liệu lấy từ log job vì artifact không tải được qua proxy review)
| Route | Build | Thư viện / DLL | Tổng DLL đi kèm | Phụ thuộc runtime | Decode 10 file | So với C (mosaic blake3 + metadata) |
|---|---|---|---|---|---|---|
| A vcpkg (`libraw[core]`, classic) | ~7,5 phút cold (vcpkg build 9 gói gồm jasper, lcms2) | `raw_r.lib` / `raw_r.dll` (+ `raw.dll`) | 3,86 MB (6 DLL) | libz, **lcms2**, (jasper, jpeg62 có trong bin) | 10/10 ok | 10/10 trùng |
| **B CMake submodule** | **145 s cold** (gồm vcpkg zlib + libjpeg-turbo) | `libraw.lib` / `libraw.dll` 1,16 MB, 68 export | **2,03 MB** (libraw + libz + jpeg62) | libz.dll, jpeg62.dll, MSVC CRT | 10/10 ok | 10/10 trùng |
| C `cc` static | 2 phút 50 s (cả crate) | static, không DLL | — | chỉ MSVC CRT | 10/10 ok | (tham chiếu) |

- **Win↔Linux (SQ3, AC-F01-05/06):** job `compare` so route C Windows với Linux: **0 khác biệt**; A và B trùng C ở cả 10 file ⇒ cả ba route Windows trùng Linux. Phiên bản báo về: `0.22.3-Release`, source SHA `cf02d66e…` ở mọi route.
- **Thời gian `unpack` median Windows (route B, ms):** X-T5 1810 · GFX100S 79 · A7 IV 53 · R6 93 · 5D IV 581 · Z6 II 455 · S5 92 · E-M1 III 447 · K-1 559 · Q2 479. Route A/C cùng bậc (C: X-T5 1560–2364 giữa hai run) ⇒ runner dùng chung nhiễu, chỉ dùng làm bậc độ lớn; ngân sách NFR-001 đo lại trên máy tham chiếu (SPEC-F04).
- **Phát hiện F01-W1:** `cmake --install` không chép `libz.dll`/`jpeg62.dll`; thiếu chúng `decode_report.exe` thoát im lặng (loader lỗi). Đã sửa workflow (chép DLL runtime vào `bin/`) và bước decode giờ fail theo exit code. ⇒ **Installer (SPEC-D01) phải đóng gói libraw.dll + libz.dll + jpeg62.dll** và có smoke test chạy `.exe` sạch.
- **Phát hiện F01-W2:** vcpkg đặt tên `raw_r.lib`/`raw.lib` (không phải `libraw.lib`) và kéo thêm lcms2/jasper ⇒ `build.rs` dò thêm `raw_r`; route A tăng bề mặt license (JasPer, lcms2) và thời gian build.
- **Phát hiện F01-W3:** job `compare` ban đầu báo xanh dù không so được (thiếu submodule, lỗi bị nuốt) ⇒ đã sửa (checkout submodule, bash `-eo pipefail`). Bài học cho CI thật: mọi bước kiểm chứng phải fail khi thiếu dữ liệu.
- Route A còn đỏ ở bước upload artifact (DLL nằm ngoài workspace) — lỗi script, không ảnh hưởng kết quả decode.
- **cargo-xwin (SQ4)** vẫn bị chặn trong container (aka.ms 403); không cần cho quyết định vì CI Windows thật đã chạy.

## 0. Câu trả lời spike
| Câu hỏi | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 Route Windows DLL tái lập, ≤ 15'/≤ 2' | **Có (route B)**: 145 s cold trên windows-latest, DLL 1,16 MB; warm chưa đo riêng (cache sccache/vcpkg) — §0b. Linux:  (chưa chạy trên Windows). Gợi ý từ Linux: build LibRaw 0.22.3 bằng CMake mất 16,8 s (4 core) | §2.1 |
| SQ2 `literaw-raw-sys` build cả 2 target, cùng phiên bản | **Có**: Windows A/B/C và Linux đều báo 0.22.3 / `cf02d66e` (§0b). Linux chi tiết: : Linux Có (vendored 0.22.3, cả cmake lẫn cc, và system 0.21.2 với bindings regen). Windows: không kết luận | §2.1 |
| SQ3 Mosaic hash + metadata trùng Win↔Linux | **Có: 0 khác biệt, 10/10 file, cả 3 route** (§0b). Thay thế: so sánh nội bộ Linux L1 (cmake, `.so`) vs C (cc, static): **0 khác biệt, 10/10 file** | §2.2 |
| SQ4 cargo-xwin dùng được (D1/D2) | **Không (bị chặn)**: `cargo xwin` cài được (v0.25.0) nhưng bước tải MSVC CRT/SDK thất bại: proxy 403 tới `aka.ms` (cần thêm host Microsoft vào allowlist mạng). D1 và D2 chưa thử được | §2.1 |
| SQ5 Nghĩa vụ license thỏa được | **Dự kiến Có, chờ Legal**: link động (`.so`/DLL), không bật GPL/RawSpeed/DNG SDK; xem `license-obligations.md` | file đó |
| **Quyết định** | **Go.** Route chính Windows **B** (CMake từ submodule, DLL + libz + jpeg62) · dự phòng A (vcpkg; nặng hơn, thêm lcms2/jasper) · C chỉ cho Linux dev/CI · dev Linux L1. Điều kiện: Legal xác nhận nghĩa vụ LGPL/CDDL (SQ5), installer đóng gói 3 DLL (F01-W1) | ADR-011

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-F01-01 | REQ-F01-01, 10 | TC-INT-SPKRAW-001 | Một phần: báo cáo + ma trận + ADR nháp có; Windows chưa chạy; commit chỉ trên `spike/f01-libraw` | file này, ADR-011 |
| AC-F01-02 | REQ-F01-02, 12 | TC-INT-SPKRAW-002, TC-PERF-SPKRAW-001 | **Đạt (Route A T-F01-02 & Route B/C T-F01-03)**: Route A (vcpkg): lạnh 111,70 s, ấm 3,72 s, `raw_r.dll` 1,11 MB (6 DLL 3,633 MB), 58 export, OpenMP tắt. Route B (`tools/libraw-cmake/CMakeLists.txt` + `third_party/libraw@0.22.3` `cf02d66e`): lạnh **6,32 s** (5,32 s qua `vendored::build_cmake`), ấm **0,10 s**, `libraw.dll` 1,109 MB (3 DLL 1,86 MB: `libraw.dll`+`libz.dll`+`jpeg8.dll`), 58/58 export (9/9 bắt buộc), `caps=0xc0` (ZLIB+JPEG, không OpenMP/lcms2/jasper/GPL), `dumpbin /dependents` smoke exe thấy `libraw.dll` động. Route C (`vendored::build_cc`): lạnh **4,11 s**, chỉ sinh `raw_static.lib` (4.136.424 B, 79 object, 0 DLL) ⇒ **không tạo được DLL** trên Windows | §2.1 |
| AC-F01-03 | REQ-F01-03, 04, 11 | TC-INT-SPKRAW-003 | **Đạt (Linux & T-F01-03 WSL)**: submodule `third_party/libraw` ghim tag `0.22.3` (`cf02d66e`); WSL Ubuntu 26.04 (g++ 15.2.0, CMake 4.5.1 uv cache, `LIBRAW_NO_EXTERNAL=1` do WSL chưa cài `zlib1g-dev`/`libjpeg-turbo8-dev`): Route B `libraw.so` (1.432.464 B, 57 export, lạnh 7,73 s, ấm 0,55 s) và Route C `libraw_static.a` (2,0 MB, 0 `.so`, lạnh 34,05 s) đều liên kết chạy smoke in `LibRaw 0.22.3-Release`; unit test `vendored::tests` xanh (2/2) | §2.1 |
| AC-F01-04 | REQ-F01-04 | TC-INT-SPKRAW-004 | **Đạt (T-F01-04, trừ `LIBRAW_NO_VENDOR` chưa chạy)**: `tests::links_libraw_matching_header_version` xanh trên WSL (vendored cmake; `LIBRAW_DIR`) và Windows MSVC (vendored cmake route B; `LIBRAW_DIR` route A vcpkg; `LIBRAW_DIR` route B); 56 layout assert `const _` biên dịch trên cả 2 target; `dumpbin /dependents` test exe thấy `libraw.dll` (B) / `raw_r.dll` (A) động | §2.4 |
| AC-F01-05 | REQ-F01-05, 06 | TC-INT-SPKRAW-005, 006, TC-UNIT-SPKRAW-001 | **Một phần**: 10/10 file giải mã OK trên Linux, JSON hợp lệ schema; `TC-UNIT-SPKRAW-001` xanh (`crates/literaw-raw-sys/tests/compare_report.rs`, 3/3 pass); so Win↔Linux chưa chạy | §2.2 |
| AC-F01-06 | REQ-F01-07 | TC-INT-SPKRAW-007 | **Đạt**: 7 file hỏng (cắt 50% ARW/CR3/RAF/DNG/NEF, ARW 4 KB, 0 byte) → `status:"error"`, `libraw_code=-100009` (`LIBRAW_IO_ERROR`), exit 0, không panic/crash | §2.2 |
| AC-F01-07 | REQ-F01-08 | TC-INT-SPKRAW-008 | Đạt phần kỹ thuật (chờ Legal ký V-Q2): cờ build không có GPL/RawSpeed/DNG SDK; checklist LGPL-2.1/CDDL-1.0 + bảng BOM build-time/runtime hoàn chỉnh; `cargo deny check licenses bans sources` xanh | `license-obligations.md` |
| AC-F01-08 | REQ-F01-09 | TC-INT-SPKRAW-009 | **Chưa thực hiện được**: `LIBRAW_PREBUILT` được hỗ trợ trong `build.rs` nhưng không có artifact CI; xwin bị chặn mạng | §2.1 |

## 2. Ngân sách & số đo
### 2.1 Build
| Route | Build OK | Lạnh | Ấm | Thư viện/kích thước | Phụ thuộc runtime | Export `libraw_*` | LibRaw version/SHA | Ghi chú |
|---|---|---|---|---|---|---|---|---|
| A vcpkg (Windows, T-F01-02 local) | Có | 111,70 s (1,5 phút gói + tải tool) | 3,72 s (vcpkg binary cache: 1,1 s, 9 gói trong 179 ms) | `raw_r.dll` 1.164.288 B (1,11 MB), `raw_r.lib` 179.862 B; tổng 6 DLL = 3.809.280 B (3,633 MB: `raw_r`, `raw`, `jpeg8`, `lcms2-2`, `jasper`, `libz`) | `lcms2-2.dll`, `libz.dll`, `jpeg8.dll`, `WS2_32.dll`, MSVC CRT (không `vcomp*`) | 58 (`dumpbin /exports`, 9/9 bắt buộc đạt) | 0.22.3 / vcpkg `27c5bb0a` | Windows 11 Pro 10.0.26300, Ryzen 9 9950X3D, MSVC 19.44.35230; `vcpkg.json` manifest + `builtin-baseline`, feature `dng-lossy`, OpenMP tắt; SHA256 `raw_r.dll` lạnh=ấm (`54297fdc…`) |
| B CMake submodule (Windows, T-F01-03 local) | Có | 6,32 s (CLI CMake+Ninja; 5,32 s qua `vendored::build_cmake`) | 0,10 s (incremental build+install) | `libraw.dll` 1.162.752 B (1,109 MB), `libraw.lib` 180.186 B; tổng 3 DLL = 1.950.208 B (1,86 MB: `libraw.dll`, `libz.dll`, `jpeg8.dll`) | `libz.dll`, `jpeg8.dll`, `WS2_32.dll`, MSVC CRT (`MSVCP140`, `VCRUNTIME140*`, UCRT; không `vcomp*`, không `lcms2`, không `jasper`) | 58 (`dumpbin /exports`, 9/9 bắt buộc; 2 lần build sạch trùng 58/58 export) | 0.22.3 / `cf02d66e…` | Windows 11 Pro 10.0.26300, Ryzen 9 9950X3D, MSVC 19.44.35230, CMake 4.4.4, Ninja 1.12.1; `tools/libraw-cmake/CMakeLists.txt` (79 nguồn `Makefile.am`); `smoke_b.exe` in `LibRaw 0.22.3-Release (0x1603, caps=0xc0)` và `dumpbin /dependents` thấy `libraw.dll` động (SHA256 khác giữa 2 lần do PE timestamp mặc định MSVC: `cc667300…` vs `d648f09f…`) |
| C cc build.rs (Windows, T-F01-03 local) | Có (static-only; **không DLL**) | 4,11 s (`cc` 1.15.0 `parallel`, `NUM_JOBS=16`) | — | `raw_static.lib` 4.136.424 B (79 COFF object, **0 DLL**) | `smoke_c.exe` chỉ phụ thuộc `KERNEL32.dll` + MSVC CRT (link tĩnh, không `libraw.dll`) | — (static archive) | 0.22.3 / `cf02d66e…` | `crates/literaw-raw-sys/build/vendored.rs::build_cc` (`/EHsc`, `LIBRAW_NODLL`, `USE_ZLIB`, `USE_JPEG`); `smoke_c.exe` in `LibRaw 0.22.3-Release (0x1603, caps=0xc0)`. **Kết luận có bằng chứng:** `cc::Build` chỉ sinh static `.lib` qua `lib.exe`, không sinh được DLL ⇒ không thỏa LGPL-2.1 trên Windows |
| L1 Linux submodule, cmake (route B) | Có | 16,8 s (container CI 4 vCPU); T-F01-03 WSL: **7,73 s** (`LIBRAW_NO_EXTERNAL=1`) | 0,2 s (`cargo build`); T-F01-03 WSL: **0,55 s** | `libraw.so` 1.405.824 B (CI); WSL `LIBRAW_NO_EXTERNAL=1`: 1.432.464 B | CI: libz, libjpeg.so.8, libstdc++; WSL (`NO_EXTERNAL`): libstdc++, libm, libc (không libgomp) | 57 (`nm -D`, 9/9 bắt buộc) | 0.22.3 / `cf02d66e…` | OpenMP tắt; WSL Ubuntu 26.04 (g++ 15.2.0, CMake 4.5.1 uv cache, thiếu `zlib1g-dev`/`libjpeg-turbo8-dev` nên đo với `LIBRAW_NO_EXTERNAL=1`); `smoke_b` in `LibRaw 0.22.3-Release (0x1603, caps=0x0)` |
| L1' Linux submodule, cc (route C) | Có (static-only) | 36,4 s (`cc` `parallel`, CI); T-F01-03 WSL: **34,05 s** (tuần tự, `-std=c++11`, `LIBRAW_NO_EXTERNAL=1`) | — | static (`libraw_static.a` 2,0 MB, 0 `.so`) | libstdc++, libm (không libgomp, không `libraw.so`) | — (static) | 0.22.3 / `cf02d66e…` | `smoke_c` in `LibRaw 0.22.3-Release (0x1603, caps=0x0)`; mosaic/metadata trùng L1 |
| L2 Linux system (`libraw-dev`) | Có (`--features regen-bindings`) | 24,4 s | — | `libraw.so.23` hệ thống (có libgomp) | — | — | **0.21.2** (Ubuntu 24.04 `0.21.2-2.1ubuntu0.24.04.2`) | khác bản ghim → loại khỏi so sánh chuẩn |
| D1 xwin nguồn | **Bị chặn** | — | — | — | — | — | — | `Failed to setup MSVC CRT`: `aka.ms:443` 403 từ proxy mạng |
| D2 xwin prebuilt | **Bị chặn/chưa thử** | — | — | — | — | — | — | không có artifact CI + không tải được SDK |

Môi trường: container Linux x86_64 (Ubuntu 24.04), Intel Xeon @ 2.10 GHz, 4 vCPU, 15 GB RAM; rustc/cargo 1.97.0; cmake hệ thống; gcc/g++ hệ thống; clang/libclang 18 (bindgen 0.72.1 chỉ cho `regen-bindings`). Runner image Windows, MSVC, Windows SDK, vcpkg commit: **không có**.
Thời gian "lạnh" = target dir mới gồm cả biên dịch các crate phụ thuộc (serde_json, blake3, sha2, cc…); không gồm tải crate.

**Khác biệt phiên bản (REQ-F01-11):** bản ghim 0.22.3 (submodule) vs hệ thống 0.21.2. Khác biệt đo được trên 10 file: X-T5 và GFX100S có `height` khác (5178 vs 5184; 8746 vs 8752 — crop khác), X-T5 trên 0.21.2 không có ma trận màu (`rgb_cam` = ma trận đơn vị, `cam_xyz` = 0, `pre_mul` = 1), **mosaic blake3 giống nhau ở cả 10 file**. Vì thế bindings đã commit chỉ hợp lệ cho đúng phiên bản header (dòng đầu `// libraw-version: 0.22.3`); `build.rs` yêu cầu `regen-bindings` khi header khác (L2, và mọi target Windows vì chưa commit bindings Windows).

### 2.2 Giải mã (Linux, 10 lần lặp/file, release; "MP" = raw_width×raw_height)
| File (camera) | MP | Decoder LibRaw | OK | `unpack` L1 cmake median/p95 (ms) | `unpack` C cc median/p95 (ms) | `unpack` L2 sys 0.21.2 median/p95 (ms) | Peak RSS L1 (MB) | L1 vs C |
|---|---|---|---|---|---|---|---|---|
| Fujifilm X-T5 RAF (X-Trans, 14-bit nén) | 40,9 | fuji_compressed_load_raw | OK | 2318 / 2591 | 2057 / 2169 | 942 / 1115 | 125,3 | 0 khác biệt |
| Fujifilm GFX100S RAF (Bayer 16-bit không nén) | 103,4 | unpacked_load_raw | OK | 129 / 139 | 123 / 134 | 120 / 133 | 403,8 | 0 |
| Sony A7 IV ARW | 33,0 | unpacked_load_raw | OK | 80 / 82 | 83 / 89 | 81 / 89 | 139,3 | 0 |
| Canon R6 CR3 (file mẫu 3407×2271 hiệu dụng, ~5 MB) | 8,55 | crxLoadRaw | OK | 94 / 99 | 89 / 105 | 47 / 53 | 32,0 | 0 |
| Canon 5D Mark IV CR2 | 31,3 | lossless_jpeg_load_raw | OK | 740 / 892 | 654 / 683 | 694 / 796 | 145,7 | 0 |
| Nikon Z6 II NEF (lossless nén) | 24,5 | nikon_load_raw | OK | 481 / 497 | 480 / 496 | 503 / 557 | 109,0 | 0 |
| Panasonic S5 RW2 | 24,4 | panasonicC6_load_raw | OK | 73 / 86 | 86 / 104 | 93 / 101 | 107,8 | 0 |
| Olympus E-M1 III ORF | 20,5 | olympus_load_raw | OK | 486 / 513 | 493 / 537 | 643 / 663 | 66,2 | 0 |
| Pentax K-1 PEF | 36,6 | pentax_load_raw | OK | 588 / 622 | 676 / 828 | 591 / 668 | 141,7 | 0 |
| Leica Q2 DNG (không nén) | 47,4 | packed_dng_load_raw | OK | 456 / 507 | 393 / 471 | 474 / 576 | 200,8 | 0 |
| (hỏng) ARW cắt 50% | — | — | error | `unpack`, code -100009 | | | — | — |
| (hỏng) ARW 0 byte | — | — | error | `open_buffer`, code -100009 | | | — | — |
| (hỏng) ARW cắt còn 4 KB | — | — | error | `open_buffer`, code -100009 | | | — | — |
| (hỏng) CR3/RAF/DNG/NEF cắt 50% | — | — | error ×4 | `unpack`, code -100009 | | | — | — |

- Cột Win (OK, median/p95, RSS Win) và "khác biệt Win↔Linux": **chưa chạy**.
- `open_buffer` median ≈ 0,13–0,21 ms ở mọi file (đọc nguyên file vào RAM trước; thời gian đọc file không tính).
- Cả 10 file đều cho mosaic `raw_image_u16` (CFA/mosaic 1 kênh); không file nào rơi vào `color3/4_image`/float.
- Peak RSS lấy từ `VmHWM` sau khi reset qua `/proc/self/clear_refs`, gồm buffer file đọc vào RAM + mosaic; GFX100S (103 MP, 16-bit) = 404 MB; chưa có file đúng 61 MP.
- Ghi nhận cảnh báo ngân sách (tham khảo NFR-001, > 500 ms ở ~24 MP): X-T5 (2,3 s, 41 MP, nén Fuji) và 5D IV (0,74 s) và Pentax (0,59 s) vượt; Nikon Z6 II 0,48 s sát ngưỡng. Thử riêng với OpenMP bật (cmake `-DLIBRAW_USE_OPENMP=ON`): X-T5 2192 → 1604 ms, R6 96 → 64 ms, 5D IV không đổi; hash mosaic không đổi. Chưa điều tra vì sao 0.21.2 hệ thống giải X-T5 nhanh hơn (942 ms) — có thể do 0.21.2 coi X-T5 là camera chưa biết (crop và ma trận khác) → mở mục §6.
- stderr: LibRaw in `Unexpected end of file` khi cắt cụt (không ảnh hưởng exit code).

### 2.3 Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Build Windows lạnh (route chọn B) | ≤ 15 phút | 145 s (CI `windows-latest`, §0b); 6,32 s local (T-F01-03, ZLIB+JPEG sẵn) | windows-latest / Win 11 Ryzen 9 9950X3D | Đạt |
| Build Windows ấm (route chọn B) | ≤ 2 phút | 0,10 s incremental (T-F01-03 local) | Win 11 Ryzen 9 9950X3D | Đạt (local) |
| `cargo build -p literaw-raw-sys` Linux lạnh | ≤ 5 phút | 24,3 s (dev, target mới, 4 vCPU); Route B WSL 7,73 s, Route C WSL 34,05 s | container ở §2.1 / WSL Ubuntu 26.04 | Đạt |
| Kích thước DLL + phụ thuộc | ≤ 5 MB | Windows Route B: **1,86 MB** (3 DLL: `libraw.dll` 1,109 MB + `libz.dll` 0,087 MB + `jpeg8.dll` 0,664 MB); Linux: `libraw.so` 1,37–1,41 MB | Win 11 / Linux | Đạt |
| Khác biệt Win↔Linux | 0 | chưa chạy; nội bộ Linux L1 vs C = 0 | — | không kết luận |
| `unpack` 24 MP (tham khảo) | cảnh báo nếu > 500 ms | Z6 II 24,5 MP: 481 ms; S5 24,4 MP: 73 ms | container ở §2.1 | — |

### 2.4 Bindings và `build.rs`
- bindgen 0.72.1 (feature `regen-bindings`, runtime libclang 18.1.1); allowlist `libraw_.*` (hàm, kiểu), `LIBRAW_.*` (biến/const); `layout_tests(true)`. Đếm trong file đã commit (T-F01-04, `grep` đầu dòng):

  | Target | `pub fn libraw_*` | `pub struct`/`union` | `pub type` | `pub const` | layout assert `const _` |
  |---|---|---|---|---|---|
  | `x86_64-unknown-linux-gnu` | 57 | 61 | 21 | 82 | 56 |
  | `x86_64-pc-windows-msvc` | 58 (thêm `libraw_open_wfile`) | 57 | 18 | 82 | 56 |
- Quyết định Q4 (thực thi T-F01-04): commit sẵn bindings theo target (`src/bindings/<target>.rs`, dòng 1 `// libraw-version: 0.22.3`); `build.rs` tự regen (cần `--features regen-bindings`) nếu marker khác phiên bản header hoặc `LIBRAW_REGEN_BINDINGS=1`. Bindings Windows sinh trên MSVC (`long` 32-bit làm layout khác Linux).
- Thứ tự phát hiện: `LIBRAW_PREBUILT` → `LIBRAW_DIR` → `LIBRAW_NO_VENDOR=1` → vendored (`LIBRAW_VENDOR_MODE=cmake|cc`). Đã chạy (T-F01-04, `cargo test -p literaw-raw-sys`):

  | Nguồn | WSL Ubuntu (x86_64-linux-gnu) | Windows 11 MSVC 14.44 (x86_64-pc-windows-msvc) |
  |---|---|---|
  | vendored cmake (mặc định) | xanh, route L1, `.so` động (`LIBRAW_NO_EXTERNAL=1`, CMake uv) | xanh, route B, `libraw.dll` (`dumpbin /dependents`); cần `CMAKE_PREFIX_PATH`=vcpkg cho ZLIB khi configure lạnh |
  | `LIBRAW_DIR` | xanh (prefix cài của route L1) | xanh: route A vcpkg → `raw_r.dll`; route B → `libraw.dll` |
  | `LIBRAW_NO_VENDOR=1` | **chưa chạy**: WSL không có `pkg-config`/`libraw-dev` (build.rs báo lỗi hướng dẫn cài) | n/a (chỉ Linux) |
  | `LIBRAW_PREBUILT` | chưa chạy (thuộc T-F01-07 cargo-xwin) | — |
- Windows: DLL không được build.rs sao chép (contract §3); test exe chạy khi thêm `<prefix>\bin` vào `PATH` (thiếu → `STATUS_DLL_NOT_FOUND`). Clippy `-D warnings` xanh trên cả 2 host.
- Example `decode_report`: đã có `RUST_BACKTRACE=1` chạy sạch, mọi `unsafe` có `// SAFETY:`; JSON của L1/C/L2 và file hỏng đều hợp lệ với `decode-report.schema.json` (kiểm bằng `jsonschema` Draft 2020-12).

## 3. Ma trận quyết định (điền từ plan §2.6)
Chỉ điền ô có bằng chứng. "KKL" = không kết luận (chưa chạy trên Windows). Không tính tổng vì thiếu 4 tiêu chí gate.
| Tiêu chí | Trọng số | A | B | C | Ghi chú |
|---|---|---|---|---|---|
| Build DLL tái lập (Gate) | 20 | KKL | KKL | KKL (cc tạo static; dự kiến loại ở gate DLL) | Linux: B tạo `.so`, cc tạo static (đo) |
| Nhất quán Win↔Linux (Gate) | 20 | KKL | KKL | KKL | Linux L1 vs C: 0 khác biệt |
| License (Gate) | 15 | KKL | KKL (DLL, đề xuất) | KKL (static → khó LGPL, đề xuất loại cho Windows) | chờ Legal (Q2) |
| Thời gian build (Gate ấm) | 10 | KKL | KKL | KKL | Linux: cmake 16,8 s, cc 36,4 s |
| Kiểm soát phiên bản | 10 | KKL (phụ thuộc baseline vcpkg) | 5 (tag+SHA ghim, `git submodule`) | 5 (cùng nguồn) | A: chưa kiểm port vcpkg |
| Dev WSL | 10 | n/a (Windows only) | 4: submodule + cmake; cần `cmake`, `libz-dev`, `libjpeg-dev`, tùy chọn libclang | 5: chỉ cần compiler C++ (bỏ cmake), nhưng static | đếm bước: init submodule, `cargo build` |
| cargo-xwin | 5 | KKL | KKL (D1 refuse cmake cross; cần `LIBRAW_VENDOR_MODE=cc` hoặc PREBUILT) | KKL | xwin bị chặn mạng |
| Bảo trì | 10 | KKL | 4: đổi tag + diff `sources.txt` (79 file từ `Makefile.am`) | 4 | theo dõi `Makefile.am` mỗi release |
| **Tổng** | 100 | — | — | — | không tính |

## 4. i18n / Tooltip / Guide / A11y
- n/a (không UI). Ánh xạ mã lỗi LibRaw → `E_DECODE_*` đề xuất: `LIBRAW_IO_ERROR` (-100009) khi cắt cụt/0 byte → `E_DECODE_CORRUPT`; `LIBRAW_FILE_UNSUPPORTED` → `E_DECODE_UNSUPPORTED_CAMERA` (chưa gặp trong bộ mẫu — chưa kiểm chứng). Chỉ là đề xuất cho SPEC-P01.

## 5. Hiến chương
- [~] 8.2 không GPL, link động — Linux: động (route B); Windows chưa kiểm; `cargo deny check` xanh cho cây phụ thuộc mới (cc, bindgen, blake3, sha2)
- [x] 12.1 không panic xuyên FFI — `catch_unwind` + mọi mã lỗi kiểm; 7 file hỏng không crash
- [x] 12.2 `unsafe` có `// SAFETY:`
- [x] 13.1 spike trên `main` trong `spikes/` (CHG-014) — chưa push, chưa merge
- [x] 1.4 báo cáo không chứa đường dẫn đầy đủ — chỉ tên file

## 6. Vấn đề tồn đọng & ngoại lệ
- **Toàn bộ phần Windows chưa được chạy**: route A/B/C, `dumpbin`, so sánh Win↔Linux (AC-F01-02/04/05/08), đo thời gian build Windows (SQ1). Việc đầu tiên khi có Actions: chạy `spike-libraw.yml` (có thể có lỗi vì chưa từng chạy: tên `libraw.lib`/`raw.lib`, generator Ninja + vcpkg toolchain, bindgen/libclang trên runner, ký hiệu export `LIBRAW_BUILDLIB`).
- **cargo-xwin bị chặn**: cần cho phép host Microsoft (`aka.ms` và các host tải CRT/SDK mà xwin dùng) hoặc dùng artifact SDK đã splat sẵn; D1/D2 chưa thử.
- X-T5 `unpack` 2,1–2,3 s trên 0.22.3 (nén Fuji) so với 0,94 s trên 0.21.2 hệ thống; chưa rõ nguyên nhân (khác crop/camera-data; không phải mosaic). Cần điều tra trước khi chốt ngân sách NFR-001 (P01).
- Phiên bản hệ thống 0.21.2 không có dữ liệu màu X-T5 → L2 không dùng làm chuẩn so sánh (đã ghi, REQ-F01-11).
- Chưa kiểm: file CR3 thực sự lớn (mẫu R6 chỉ 8,55 MP), RAM đỉnh 61 MP, DNG deflate/lossy (zlib/jpeg bật nhưng không có mẫu đúng loại), JPEG2000.
- Q1: đề xuất DLL ở mọi cấu hình Windows (ADR-011 đề xuất) · Q2 chờ Legal · Q3: ghim 0.22.3 (bản mới nhất có tag lúc đo) · Q4: commit bindings theo target (Linux + Windows MSVC, T-F01-04) · Q5: OpenMP tắt (đo: bật nhanh hơn 10–30% ở vài decoder → xem lại trong P01) · Q6, Q7: chưa xử lý.
- Defect `XPLAT_MISMATCH`: chưa có dữ liệu Windows để phát hiện.
- Chuyển sang P01: `build.rs` đa nguồn, `decode_report`/`compare_decode_report`, `sources.txt`, `tools/libraw-cmake/CMakeLists.txt` (viết lại/cherry-pick có review).
- RISK-001 (`docs/01-pm/05_RISK_BLOCKER_REGISTER.md`) **chưa cập nhật** (ngoài phạm vi worktree được giao); đề xuất để PM cập nhật sau khi có kết quả Windows.
- Mẫu RAW không nằm trong repo (`LITERAW_TESTDATA`), `testdata/spike-f01/MANIFEST.json` có đường dẫn tương đối không chứa `:` cho Windows; file cục bộ ở môi trường đo dùng tên có `:` nên đã tạo symlink tạm ngoài repo.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Legal (license): ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q2: Legal xác nhận LGPL-2.1 (link động, kèm notices + nguồn LibRaw) trước P01 Approved; installer đóng gói 3 DLL.
- [ ] V-Q3: Điều tra X-T5 `unpack` 2,1–2,3 s (0.22.3) vs 0,94 s (0.21.2) trước khi chốt ngân sách NFR-001 (P01).
- [ ] V-Q5: Đo lại OpenMP bật/tắt (bật nhanh hơn 10–30% ở vài decoder) trong P01; chỉ bật nếu lợi ≥ 20% và qua license/DLL gate.
