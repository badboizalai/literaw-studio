---
id: ADR-011
status: accepted          # proposed|accepted|deprecated|superseded by ADR-xxx
date: 2026-12-16
deciders: []              # Tech Lead (chờ), Legal (license), QA/Release (CI)
---
# ADR-011 — Chọn route build LibRaw: CMake từ submodule, link động (DLL), bindings commit sẵn

> **Cập nhật 2026-12-16:** đã đo trên `windows-latest` (MSVC 14.52, run 49886965805): route A/B/C đều decode 10/10 file, mosaic + metadata trùng Linux 0 khác biệt; route B build cold 145 s, DLL 1,16 MB (tổng 2,03 MB kèm libz/jpeg62). Chi tiết: `specs/features/SPEC-F01-spike-libraw-build/verification.md` §0b. Trạng thái: **Accepted 2026-12-17** (PO ủy quyền duyệt thay Tech Lead + Legal, SQ5; Legal xác nhận license LibRaw bằng văn bản trước GA).

> **Chốt 2026-12-17 (Q-F01-01..07):** DLL động ở mọi cấu hình Windows (route B); license nhánh **LGPL-2.1** (Legal xác nhận trước P01 Approved); ghim **0.22.3**; commit sẵn bindings (`regen-bindings` để sinh lại); **OpenMP tắt**; CI ghim **`windows-2022`** cho release/nightly + job canary `windows-latest`; bindgen/vcpkg/CMake wrapper là dev/CI-only qua license gate.

## Bối cảnh và vấn đề
RISK-001 (build LibRaw cho MSVC) là rủi ro số 1 của đường găng. ADR-004 (LibRaw + bindgen) tự mâu thuẫn "build tĩnh" vs "DLL động"; `01_CI_CD.md` nightly dùng triplet tĩnh, release dùng DLL; `02_DEV_ENV_WSL.md` §5 dùng `cc` trong `build.rs`. DEC-002 đã quyết **DLL trên Windows**, Linux dev cho phép tĩnh/hệ thống. ADR này giải quyết mâu thuẫn bằng một quy tắc: **LibRaw là thư viện động trên Windows ở mọi cấu hình (kể cả test/nightly)**, và chọn cách build cụ thể.

## Yếu tố quyết định
- LGPL-2.1/CDDL-1.0: DLL thay được, nguồn cung cấp được (DEC-002).
- Một nguồn, một phiên bản ghim (tag + SHA) cho Windows và Linux (REQ-F01-11).
- Tái lập, nhanh (≤ 15'/≤ 2' Windows), ít bước thủ công trên WSL.
- Không phụ thuộc libclang ở máy dev thường ngày.
- Không GPL / RawSpeed / DNG SDK (Hiến chương 8.2).

## Các phương án
- A — vcpkg port `libraw` (DLL `x64-windows`).
- B — CMake wrapper tự viết (`tools/libraw-cmake`) trên submodule `third_party/libraw` (tag ghim).
- C — `cc` trong `build.rs` (static archive).
- D — cargo-xwin (chỉ dev/smoke; không phát hành).
- L2 — `libraw-dev` hệ thống (chỉ dev Linux).

## Quyết định (đã có số đo Windows; chờ duyệt)
1. **Route chính Windows: B** (CMake từ submodule, `BUILD_SHARED_LIBS=ON`, OpenMP tắt, zlib+libjpeg bật). **Dự phòng: A** nếu B không build được trên MSVC (đo: A build ~7,5 phút cold, kéo thêm lcms2 + jasper, tên `raw_r.dll`). Installer phải kèm `libraw.dll`, `libz.dll`, `jpeg62.dll` (phát hiện F01-W1). **C không dùng cho Windows** (`cc` chỉ tạo static archive — đã xác nhận trên Linux — nên không thỏa DLL); giữ C làm đường Linux dev/nội bộ không phân phối.
2. **Linux dev (WSL): L1** = cùng submodule/cùng `sources.txt` qua cmake; `LIBRAW_NO_VENDOR=1` (L2) chỉ để thử nhanh và bị loại khỏi so sánh khi khác bản ghim (đo: Ubuntu 24.04 có 0.21.2, thiếu dữ liệu màu X-T5 và crop khác ở X-T5/GFX100S, mosaic vẫn trùng).
3. **Phiên bản**: ghim LibRaw **0.22.3** (commit `cf02d66eb5c19d4e46df7aee0582e47a4918509a`), submodule; vá cục bộ đặt ở `third_party/patches`.
4. **Link**: Windows luôn `dylib` (DLL + import lib); `build.rs` không sao chép DLL; installer đóng gói (SPEC-D01). Trả lời Q1: DLL ở mọi cấu hình Windows.
5. **Bindings**: commit sẵn `src/bindings/<target>.rs` kèm dòng đánh dấu phiên bản; `build.rs` yêu cầu `--features regen-bindings` (bindgen + libclang) khi không có file khớp phiên bản header (trả lời Q4). Windows: tạm regen trong CI cho tới khi commit bindings MSVC sinh trên runner.
6. **OpenMP tắt** (Q5) — đo trên Linux: bật nhanh hơn 10–30% ở vài decoder (Fuji nén, CR3) nên cần xem lại ở P01 cùng chính sách luồng `rayon`.
7. Hợp đồng build/env: `contracts/raw-sys-build.md` (`LIBRAW_PREBUILT` → `LIBRAW_DIR` → `LIBRAW_NO_VENDOR` → vendored; `LIBRAW_VENDOR_MODE=cmake|cc`).

### Hệ quả
- Tốt: một nguồn ghim, build Linux 17 s (libraw) / 24 s (cả crate, lạnh); decode 10/10 file mẫu 6 hãng + DNG; mosaic giống hệt giữa cmake-`.so` và cc-static; file hỏng trả lỗi `LIBRAW_IO_ERROR` không crash.
- Xấu: tự bảo trì CMakeLists + `sources.txt` (79 file, lấy từ `Makefile.am`; cần đối chiếu mỗi bản LibRaw); thêm build-dep `cc`, tùy chọn `bindgen` (cần license gate/BOM); DLL kéo theo `zlib`/`libjpeg` phải đóng gói.
- Rủi ro còn mở: chưa biết B có build sạch bằng MSVC trên `windows-latest` không; tốc độ giải X-T5 (2,1–2,3 s trên 0.22.3 so với 0,94 s trên 0.21.2) chưa được giải thích.

### Xác nhận
- Chạy `spike-libraw.yml` trên Actions (lạnh + ấm); `dumpbin /dependents`, `/exports`; `compare_decode_report` Win↔Linux = 0 khác biệt trên 10 file mẫu; kiểm tra license với Legal; thử `cargo xwin` khi mạng cho phép tải SDK (hiện bị 403 ở `aka.ms`).
- Nếu không route nào qua gate: kích hoạt dự phòng RISK-001 (đánh giá rawler, IMP-RAW-004 lên Sprint 1; DEC-017: không phát hành rawler trong 1.0).

## Ưu/nhược từng phương án
### A — vcpkg
- Tốt: runner có sẵn vcpkg; binary cache `x-gha`; không phải tự viết build.
- Xấu: phiên bản do baseline vcpkg quyết (chưa kiểm port có 0.22.x); tên DLL/tính năng có thể đổi theo port; khó vá cục bộ. **Chưa chạy.**
### B — CMake từ submodule
- Tốt: cùng nguồn Windows/Linux, ghim tag+SHA, DLL theo thiết kế, vá được; **chạy được trên Linux** (16,8 s).
- Xấu: tự bảo trì wrapper; cross-compile (xwin) cần prebuilt hoặc chế độ cc. **Chưa chạy trên MSVC.**
### C — `cc` trong build.rs
- Tốt: không cần cmake; chạy được trên Linux (36,4 s với `parallel`); hash mosaic trùng B.
- Xấu: chỉ static archive → không thỏa DLL/LGPL đơn giản trên Windows; không cần build-dep nặng nhưng phải tự quản lý define/linking.
### D — cargo-xwin
- Tốt: smoke test từ WSL không cần máy Windows.
- Xấu: cần tải SDK Microsoft (bị chặn ở môi trường đo); chỉ dev. **Không thử được.**
### L2 — libraw hệ thống
- Tốt: nhanh nhất để thử.
- Xấu: phiên bản khác bản ghim (0.21.2), layout/bindings phải regen từ header hệ thống; kết quả khác ở X-T5/GFX100S.
## Liên kết
- SPEC-F01: `specs/features/SPEC-F01-spike-libraw-build/{spec,plan,verification}.md`; hợp đồng `contracts/raw-sys-build.md`
- ADR-001, ADR-004, ADR-009; DEC-002, DEC-016, DEC-017, DEC-018 (ADR-014), DEC-022; RISK-001, RISK-015
