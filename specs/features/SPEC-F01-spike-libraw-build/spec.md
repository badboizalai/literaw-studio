---
id: SPEC-F01
title: "Spike & ADR: build LibRaw (MSVC trên GitHub Actions + Linux/WSL) và crate literaw-raw-sys"
status: Approved            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Tech Lead (A/R) · QA/Release (CI) · Legal (license LibRaw)
kind: spike
timebox: 3 ngày làm việc (D3–D5 Sprint 0; D6 dự phòng viết ADR)
refs:
  fr: [FR-001, FR-007, FR-009]
  us: [US-001, US-011]
  nfr: [NFR-021, NFR-022, NFR-032, NFR-040]
  adr: [ADR-001, ADR-004, ADR-009]
  risk: [RISK-001, RISK-015]
  blk: [BLK-002]
  imp: [IMP-RAW-001, IMP-RAW-004]
---
# SPEC-F01 — Spike: build LibRaw (MSVC + WSL) và `literaw-raw-sys`

## 1. Bối cảnh & mục tiêu
RISK-001 (🔴16): build LibRaw (C++) cho MSVC là rủi ro số 1 của đường găng F00 → F01 → P01 → P03 → … (04_SPEC_MAP). ADR-004 chọn LibRaw + `literaw-raw-sys` (bindgen) và ADR-009 chọn release trên `windows-latest`, nhưng **cách build cụ thể** (vcpkg / CMake từ submodule / `cc` trong build.rs), **cách link** (DLL theo LGPL) và **đường dev WSL** chưa được chứng minh. Spike trả lời bằng số đo: route nào build được, tái lập được, nhanh, tuân thủ license, và cho kết quả giải mã **giống hệt** giữa Windows và Linux. Đầu ra: báo cáo + ma trận quyết định + bản nháp ADR (ADR-011 (đề xuất)) + nhánh spike làm tài liệu tham khảo cho SPEC-P01/IMP-RAW-001.

**Câu hỏi spike (phải trả lời có/không + số đo):**
- SQ1. Route nào build LibRaw **DLL** bằng MSVC trên `windows-latest` tái lập được, ≤ 15 phút lạnh / ≤ 2 phút có cache?
- SQ2. `literaw-raw-sys` (bindgen) build được trên cả `x86_64-pc-windows-msvc` (CI) và `x86_64-unknown-linux-gnu` (WSL) với cùng phiên bản LibRaw?
- SQ3. Giải mã 5 file RAW mẫu cho **mosaic hash** và metadata lõi trùng khớp giữa Windows và Linux?
- SQ4. Đường `cargo-xwin` trên WSL có dùng được (build từ nguồn hoặc link prebuilt từ CI) cho smoke test không?
- SQ5. Nghĩa vụ license (LGPL-2.1 hoặc CDDL-1.0) thỏa được với route chọn (DLL, notice, nguồn) không?

## 2. Phạm vi
- **Trong phạm vi:**
  - Nhánh `spike/f01-libraw` (không merge vào `main` — Constitution 13.1).
  - 3 route build Windows: **A** vcpkg port `libraw` (triplet dynamic `x64-windows`); **B** CMake từ submodule `third_party/libraw` (tag ghim) qua wrapper CMake; **C** biên dịch nguồn trực tiếp bằng crate `cc` trong `build.rs`. Route Linux: submodule (B/C) và `libraw-dev` hệ thống (`LIBRAW_NO_VENDOR=1`, chỉ dev).
  - Route **D** (phụ): `cargo xwin` trên WSL — build nguồn bằng clang-cl hoặc link `LIBRAW_PREBUILT` (artifact từ CI).
  - Crate `literaw-raw-sys` tối thiểu: `build.rs` (phát hiện/biên dịch/link), bindgen allowlist, `libraw_version()`; example `decode_report` (unsafe tối thiểu, có `// SAFETY:`).
  - Bộ 5–7 RAW mẫu license sạch (raw.pixls.us `data-unique`, CC0) + `testdata/MANIFEST` cho spike.
  - Báo cáo, ma trận quyết định, bản nháp ADR-011 (đề xuất), cập nhật RISK-001.
- **Ngoài phạm vi (Out of scope):**
  - API an toàn `literaw-raw`, trait `RawDecoder`, RAII, embedded JPEG (SPEC-P01, IMP-RAW-002/003).
  - Demosaic/màu (dùng `raw_image` thô; không gọi `dcraw_process` trừ khi để so sánh tham khảo).
  - Fuzzing (IMP-RAW-008), cô lập tiến trình parser (NFR-040) — chỉ ghi nhận kiến nghị.
  - rawler/rawspeed (chỉ kích hoạt nếu No-Go, xem REQ-F01-10).
  - Ký số, NSIS, phân phối DLL trong installer (SPEC-D01) — chỉ đo kích thước DLL.
  - Bộ test camera đầy đủ ≥ 200 file (FR-001 AC) — thuộc P01.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F01-01 | Ubiquitous | Spike SHALL được time-box 3 ngày làm việc trên nhánh `spike/f01-libraw`, không merge vào `main`, và kết thúc bằng báo cáo + ma trận quyết định + bản nháp ADR. | Constitution 13.1 |
| REQ-F01-02 | Event | WHEN workflow `spike-libraw.yml` chạy trên `windows-latest`, hệ thống SHALL build LibRaw (tag + commit ghim) bằng MSVC thành **DLL + import lib + header** cho mỗi route A, B, C và ghi lại thời gian build lạnh/ấm, kích thước, danh sách export, tên file DLL thực tế. | RISK-001, ADR-009 |
| REQ-F01-03 | Event | WHEN dev chạy `cargo build -p literaw-raw-sys` trên WSL Ubuntu 24.04 đã cài theo `02_DEV_ENV_WSL.md`, crate SHALL build và link LibRaw (vendored submodule mặc định, hoặc hệ thống khi `LIBRAW_NO_VENDOR=1`) không cần bước thủ công khác. | ADR-001, 02_DEV_ENV_WSL §5 |
| REQ-F01-04 | Ubiquitous | `literaw-raw-sys` SHALL chỉ chứa FFI thô sinh bởi bindgen giới hạn bởi allowlist (`libraw_*` C API + struct `libraw_data_t` và struct con cần thiết), và SHALL link LibRaw **động** trên Windows. | ADR-004, 01_REPO_STRUCTURE §2 |
| REQ-F01-05 | Event | WHEN example `decode_report` chạy trên mỗi file trong bộ mẫu (tối thiểu: RAF X-Trans, ARW, CR3, NEF, DNG), hệ thống SHALL xuất JSON theo `contracts/decode-report.schema.json` gồm metadata lõi, kích thước/CFA, blake3 của buffer mosaic, và thời gian `open_buffer`/`unpack`, trên cả Windows (MSVC) và Linux (WSL). | FR-001, FR-007 |
| REQ-F01-06 | Unwanted | IF báo cáo Windows và Linux của cùng file, cùng phiên bản LibRaw khác nhau ở `mosaic_blake3` hoặc trường metadata lõi, THEN spike SHALL ghi lỗi `XPLAT_MISMATCH` và route đó bị đánh "không đạt" tiêu chí nhất quán. | ADR-004 (A/B test), NFR-034 |
| REQ-F01-07 | Unwanted | IF file RAW bị cắt cụt/hỏng, THEN `decode_report` SHALL trả mã lỗi LibRaw được ánh xạ (không panic xuyên FFI, không crash tiến trình) và ghi `status: "error"` trong JSON. | FR-009, NFR-032, Constitution 12.1 |
| REQ-F01-08 | Ubiquitous | Cấu hình build SHALL không bật thành phần GPL (demosaic packs GPL, nếu có) hoặc thành phần cần license riêng (RawSpeed, DNG SDK), và SHALL tạo bản liệt kê nghĩa vụ license (LGPL-2.1 hoặc CDDL-1.0) cho Legal. | Constitution 8.2, BOM §16 #1 |
| REQ-F01-09 | Optional | WHERE dev dùng `cargo xwin` trên WSL, `literaw-raw-sys` SHALL hỗ trợ `LIBRAW_PREBUILT=<dir>` để link artifact Windows tải từ CI; spike SHALL ghi nhận build/run được hay không. | ADR-009 (đường phụ) |
| REQ-F01-10 | Event | WHEN hết time-box, nhóm SHALL điền ma trận quyết định và đề xuất route chính + route dự phòng; IF không route nào đạt mọi tiêu chí Go, THEN nhóm SHALL kích hoạt phương án dự phòng RISK-001 (đưa đánh giá rawler IMP-RAW-004 lên Sprint 1) và báo PM trong ngày. | RISK-001, ADR-004 |
| REQ-F01-11 | Ubiquitous | Phiên bản LibRaw SHALL được ghim (tag + commit SHA) và giống nhau giữa Windows và Linux trong mọi phép so sánh; route `libraw-dev` hệ thống SHALL báo phiên bản và bị loại khỏi so sánh nếu khác. | ADR-004 |
| REQ-F01-12 | Event | WHEN build hoàn tất, báo cáo SHALL liệt kê tính năng biên dịch (zlib cho DNG deflate, libjpeg cho DNG lossy, JPEG2000 tắt, OpenMP bật/tắt) và DLL phụ thuộc runtime (ví dụ `vcomp*.dll`, zlib, jpeg) phải đóng gói kèm. | NFR-021, ADR-009 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F01-01** (REQ-F01-01, REQ-F01-10)
  - Given spike bắt đầu D3 Sprint 0, When hết D5 (time-box 3 ngày), Then có `report.md` + ma trận quyết định có điểm số + bản nháp ADR-011 (đề xuất) trên nhánh spike; mọi SQ1–SQ5 có câu trả lời có/không kèm số đo; không commit nào của nhánh spike vào `main`.
  - Kiểm chứng: TC-INT-SPKRAW-001 (review checklist + `git log main` không chứa commit spike)
- **AC-F01-02** (REQ-F01-02, REQ-F01-12)
  - Given workflow `spike-libraw.yml` với matrix `route ∈ {A,B,C}`, When chạy 2 lần liên tiếp (lạnh, rồi có cache), Then mỗi route hoặc tạo artifact `libraw-win-x64-<route>` gồm DLL + `.lib` + headers + `build-info.json` (thời gian, kích thước, export, feature, DLL phụ thuộc) hoặc ghi rõ lỗi + log; ít nhất 1 route thành công.
  - Kiểm chứng: TC-INT-SPKRAW-002, TC-PERF-SPKRAW-001
- **AC-F01-03** (REQ-F01-03, REQ-F01-04, REQ-F01-11)
  - Given WSL Ubuntu 24.04 sạch theo `02_DEV_ENV_WSL.md` và `git submodule update --init third_party/libraw`, When `cargo build -p literaw-raw-sys` rồi `cargo run -p literaw-raw-sys --example decode_report -- --version`, Then in đúng phiên bản LibRaw ghim; với `LIBRAW_NO_VENDOR=1` thì in phiên bản hệ thống và cảnh báo nếu khác bản ghim.
  - Kiểm chứng: TC-INT-SPKRAW-003
- **AC-F01-04** (REQ-F01-04)
  - Given `literaw-raw-sys` trên Windows, When kiểm `dumpbin /dependents` của example, Then thấy DLL LibRaw (link động); `bindings.rs` chỉ chứa ký hiệu khớp allowlist (đếm hàm/struct ghi vào báo cáo).
  - Kiểm chứng: TC-INT-SPKRAW-004
- **AC-F01-05** (REQ-F01-05, REQ-F01-06)
  - Given bộ mẫu ≥ 5 file (RAF X-Trans, ARW, CR3, NEF, DNG) có license ghi trong MANIFEST, When chạy `decode_report` trên Windows (route chọn) và Linux (submodule), Then 100% file giải mã thành công trên cả hai và example `compare_decode_report` báo 0 khác biệt ở `mosaic_blake3`, `width/height/raw_width/raw_height`, `cfa`/`xtrans_pattern`, `black`, `maximum`, `cam_mul`, `rgb_cam`/`cam_xyz` (sai số float 0), `make/model/iso/shutter/aperture/focal_len`.
  - Kiểm chứng: TC-INT-SPKRAW-005, TC-INT-SPKRAW-006
- **AC-F01-06** (REQ-F01-07)
  - Given bản cắt cụt 50% của 1 file ARW và 1 file 0 byte, When `decode_report`, Then JSON có `status: "error"`, `error.libraw_code` ≠ 0, tiến trình thoát mã 0 (không crash), không panic (kiểm log).
  - Kiểm chứng: TC-INT-SPKRAW-007
- **AC-F01-07** (REQ-F01-08)
  - Given cấu hình route chọn, When rà `build-info.json` + cờ biên dịch, Then không có thành phần GPL/RawSpeed/DNG SDK; có `license-obligations.md` liệt kê nghĩa vụ cho LGPL-2.1 và CDDL-1.0 để Legal chọn.
  - Kiểm chứng: TC-INT-SPKRAW-008 (review Legal)
- **AC-F01-08** (REQ-F01-09)
  - Given WSL có `cargo-xwin` và artifact `libraw-win-x64-<route>` tải về, When `LIBRAW_PREBUILT=<dir> cargo xwin build --target x86_64-pc-windows-msvc -p literaw-raw-sys --example decode_report`, Then ghi nhận thành công/thất bại; nếu thành công, chạy `.exe` trên Windows với 1 file mẫu cho JSON trùng báo cáo CI.
  - Kiểm chứng: TC-INT-SPKRAW-009

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Build LibRaw Windows, cache lạnh | ≤ 15 phút (gate) | Actions step timing | TC-PERF-SPKRAW-001 |
| Build LibRaw Windows, cache ấm | ≤ 2 phút (gate) | Actions step timing (vcpkg x-gha / sccache) | TC-PERF-SPKRAW-001 |
| `cargo build -p literaw-raw-sys` WSL lạnh | ≤ 5 phút (mục tiêu) | `time`, máy dev ghi cấu hình | TC-PERF-SPKRAW-002 |
| `open_buffer`+`unpack` 24 MP (tham khảo cho NFR-001) | ghi nhận; cảnh báo nếu > 500 ms | `Instant` trong example, median 10 lần | TC-PERF-SPKRAW-003 |
| Peak RAM giải mã 61 MP (tham khảo NFR-017) | ghi nhận | Windows: PeakWorkingSetSize; Linux: `/usr/bin/time -v` | TC-PERF-SPKRAW-003 |
| Kích thước DLL LibRaw + phụ thuộc (tham khảo NFR-021) | ≤ 5 MB (mục tiêu) | kích thước file | TC-PERF-SPKRAW-001 |
| Nhất quán Win↔Linux | 0 khác biệt (gate) | compare tool | TC-INT-SPKRAW-006 |
| Độ chính xác màu | n/a (chưa demosaic) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Không có UI. Mã lỗi LibRaw → `E_DECODE_UNSUPPORTED_CAMERA` / `E_DECODE_CORRUPT` (05_API_CONTRACTS §2) **chỉ ghi nhận ánh xạ đề xuất** trong báo cáo; hiện thực thuộc SPEC-P01.
- Không thêm key i18n.

## 7. Dữ liệu & hợp đồng
- `contracts/ci/spike-libraw.yml` — workflow nháp (matrix route A/B/C + job Linux + job compare).
- `contracts/raw-sys-build.md` — hợp đồng `build.rs`: biến môi trường, thứ tự phát hiện, feature Cargo, cách link, allowlist bindgen.
- `contracts/decode-report.schema.json` — định dạng báo cáo giải mã dùng để so sánh Win↔Linux (và tái dùng cho test P01).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (repo + CI cơ bản; có thể chạy song song từ D3 trên nhánh spike); bộ RAW mẫu CC0 (BLK-002 — dùng `data-unique` raw.pixls.us, xác minh từng file).
- Rủi ro: vcpkg port đổi tên DLL/tính năng theo phiên bản; bindgen cần libclang trên runner Windows; OpenMP kéo `vcomp140.dll`; `windows-latest` đổi image giữa chừng; sai khác Win↔Linux do `#ifdef` nền tảng hoặc khác cờ biên dịch; LibRaw-cmake wrapper (route B) có license/bảo trì chưa xác minh.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — ADR-004 tự mâu thuẫn ("build tĩnh" ở Decision vs "chọn DLL động" cùng đoạn); `01_CI_CD.md` nightly dùng `libraw:x64-windows-static-md` (tĩnh) còn release dùng DLL; `02_DEV_ENV_WSL.md` §5 và IMP-RAW-001 dùng `cc` trong build.rs. Spike đề xuất **DLL ở mọi cấu hình Windows** (test giống bản phát hành) — cần TL xác nhận và ghi vào ADR-011 (đề xuất) thay vì sửa lặng ADR-004. — Tech Lead — D5 Sprint 0 → **Chốt 2026-12-17:** DLL động ở mọi cấu hình Windows (route B); ghi vào ADR-011 (Accepted, Go), không sửa lặng ADR-004.
- [x] Q2 — Chọn nhánh license LibRaw: LGPL-2.1 hay CDDL-1.0 (BOM §16 #1 để ngỏ). — Legal + PO — trước khi SPEC-P01 Approved → **Chốt 2026-12-17:** Chọn nhánh LGPL-2.1 (link động, DLL thay được); Legal xác nhận nghĩa vụ LGPL trước khi P01 Approved.
- [x] Q3 — Phiên bản LibRaw ghim: 0.21.x ổn định hay 0.22 (hỗ trợ body mới hơn, RISK-015)? Spike dùng bản mới nhất có tag; TL chốt. — Tech Lead — D3 Sprint 0 → **Chốt 2026-12-17:** Ghim LibRaw 0.22.3 (bản đã đo); điều tra X-T5 `unpack` chậm ở P01.
- [x] Q4 — Bindgen chạy lúc build (cần libclang ở mọi máy) hay **sinh sẵn & commit** `bindings.rs` theo target (feature `regen-bindings`)? Đề xuất: commit sẵn. — Tech Lead — D5 Sprint 0 → **Chốt 2026-12-17:** Commit sẵn `bindings.rs` theo target; feature `regen-bindings` để sinh lại.
- [x] Q5 — Bật OpenMP trong LibRaw (thêm `vcomp140.dll`, tranh chấp luồng với `rayon`) hay tắt (chỉ dùng `unpack`, không dùng xử lý của LibRaw)? Đề xuất: tắt. — Tech Lead — D5 Sprint 0 → **Chốt 2026-12-17:** Tắt OpenMP (không `vcomp140.dll`, không tranh chấp với rayon).
- [x] Q6 — `windows-latest` có thể chuyển image trong dự án; ghim `windows-2022`/`windows-2025` cho release? — QA/Release — D5 Sprint 0 → **Chốt 2026-12-17:** Ghim `windows-2022` cho release và nightly bản phát hành; job canary `windows-latest` riêng để báo sớm drift.
- [x] Q7 — bindgen, vcpkg, CMake wrapper cho LibRaw (route B) chưa có trong BOM/OSS catalog → cần license gate (dev/CI-only) và cập nhật BOM nếu được chọn. — Tech Lead — D5 Sprint 0 → **Chốt 2026-12-17:** bindgen, vcpkg, CMake wrapper là công cụ dev/CI-only qua license gate; cập nhật BOM nếu route tương ứng được dùng ở P01.
