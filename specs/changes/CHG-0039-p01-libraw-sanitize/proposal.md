---
id: CHG-0039
title: Biến LIBRAW_SANITIZE cho route build vendored của LibRaw
spec: SPEC-F01
status: Rejected
owner:
---
# CHG-0039 — `LIBRAW_SANITIZE` cho LibRaw vendored

## Vì sao
SPEC-P01 `contracts/fuzz-targets.md` yêu cầu LibRaw được build với `-fsanitize=address,fuzzer-no-link` khi fuzz. SPEC-F01 chỉ có `LIBRAW_VENDOR_MODE=cmake|cc`, chưa có cách khai báo sanitizer.

## Delta yêu cầu (đề xuất, chờ duyệt)
### ADDED
- `LIBRAW_SANITIZE=address`: route `cc`/`cmake` của `literaw-raw-sys` thêm `-fsanitize=address,fuzzer-no-link` cho mã C/C++; biến nằm trong `rerun-if-env-changed`; giá trị khác → build lỗi. Không đặt biến thì không đổi gì.

## Hiện tại (T-P01-14)
`.github/workflows/fuzz.yml` đặt `CC=clang CXX=clang++ CFLAGS/CXXFLAGS` (crate `cc`/`cmake` đọc các biến này), không sửa `build.rs`. Nếu CHG được duyệt, thay bốn biến bằng `LIBRAW_SANITIZE=address`.

## Rủi ro & phương án lui
Từ chối CHG: giữ cách đặt `CFLAGS`/`CXXFLAGS` trong CI.

## Duyệt
**2026-12-23 — Từ chối.** Giữ cách đặt `CFLAGS`/`CXXFLAGS` trong `.github/workflows/fuzz.yml`; không thêm biến `LIBRAW_SANITIZE`.
