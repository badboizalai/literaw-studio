---
id: TASKS-F01
spec: SPEC-F01
status: Draft
---
# Tasks — SPEC-F01 (Spike, time-box 3 ngày)

Mọi task làm trên nhánh `spike/f01-libraw` (không merge `main`); PR nội bộ vào nhánh spike để review. Routing theo SDD §7.2; FFI/C++ build = "concurrency/khó" → Sonnet high, leo Opus nếu fail 2 lần. **DoD chung:** `// SAFETY:` cho mọi `unsafe`; không `unwrap` ngoài test; kết quả số đo ghi vào `verification.md`; log CI đính link.

```mermaid
flowchart LR
  01-->05
  06-->05
  02-->04
  03-->04-->05-->07
  05-->09
  08-->09
  07-->09
```

## T-F01-01 — Bộ RAW mẫu license sạch + MANIFEST
- **Refs:** REQ-F01-05, AC-F01-05, BLK-002
- **Depends:** —
- **Files (phạm vi được sửa):** `testdata/spike-f01/MANIFEST.json`, `testdata/spike-f01/README.md`, `.gitattributes` (LFS cho `testdata/spike-f01/**`), file RAW (LFS)
- **Mô tả:** Chọn ≥ 5 file từ raw.pixls.us `data-unique` (CC0): RAF X-Trans, ARW, CR3, NEF, DNG (+ tùy chọn RAF Bayer, CR2, RW2, ORF). Ghi `name, camera, source_url, license, sha256, megapixels`. Tạo 2 file hỏng (cắt 50%, 0 byte) bằng script, không commit file hỏng (sinh lúc test).
- **Routing:** model=haiku · effort=low · agent=test-writer; QA (human) xác minh license từng file
- **Test trước:** schema MANIFEST (JSON) validate
- **DoD:**
  - [ ] ≥ 5 file, mỗi file có license CC0 xác minh (✔/✔²) + nguồn
  - [ ] Có ít nhất 1 file 24 MP và 1 file ≥ 45 MP (đo RAM)
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** —

## T-F01-02 — Workflow route A (vcpkg) + `libraw-build-info.ps1`
- **Refs:** REQ-F01-02, REQ-F01-12, AC-F01-02
- **Depends:** —
- **Files (phạm vi được sửa):** `.github/workflows/spike-libraw.yml`, `tools/ci/libraw-build-info.ps1`, `tools/ci/with-libraw-path.ps1`, `vcpkg.json` (manifest + `builtin-baseline`)
- **Mô tả:** Từ `contracts/ci/spike-libraw.yml`. `build-info.json`: route, thời gian, LibRaw version (từ port), tên DLL thực tế, kích thước, `dumpbin /exports` (đếm `libraw_*`), DLL phụ thuộc (`dumpbin /dependents`), feature port.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SPKRAW-002 (artifact tồn tại + JSON hợp lệ)
- **DoD:**
  - [x] Chạy lạnh + ấm, ghi M2/M3/M4
- **Trạng thái:** Done (PR #73)

## T-F01-03 — Route B (CMake từ submodule) + route C (`cc`) trên Linux & Windows
- **Refs:** REQ-F01-02, REQ-F01-03, REQ-F01-08, REQ-F01-11, AC-F01-02, AC-F01-03
- **Depends:** —
- **Files (phạm vi được sửa):** `.gitmodules`, `third_party/libraw` (submodule, tag ghim), `tools/libraw-cmake/CMakeLists.txt` (tự viết tối thiểu), `crates/literaw-raw-sys/build/vendored.rs`
- **Mô tả:** CMakeLists tối thiểu: liệt kê nguồn `src/**` cần cho C API, `BUILD_SHARED_LIBS`, define theo `contracts/raw-sys-build.md` §4. Route C: `cc::Build` C++ (`/EHsc` MSVC, `-std=c++11` Linux); ghi nhận có tạo được DLL hay chỉ static.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-SPKRAW-003 (WSL: `--version` in đúng tag ghim)
- **DoD:**
  - [x] B build được trên WSL + Windows CI (hoặc log lỗi phân tích nguyên nhân)
  - [x] C: kết luận "DLL được/không" có bằng chứng
- **Trạng thái:** Done (PR #77)

## T-F01-04 — `literaw-raw-sys`: build.rs đa nguồn + bindgen allowlist
- **Refs:** REQ-F01-03, REQ-F01-04, REQ-F01-09, AC-F01-03, AC-F01-04, IMP-RAW-001
- **Depends:** T-F01-02, T-F01-03
- **Files (phạm vi được sửa):** `crates/literaw-raw-sys/{Cargo.toml,build.rs,src/lib.rs,src/bindings/*.rs,wrapper.h}`
- **Mô tả:** Theo `contracts/raw-sys-build.md` §1–6. Bindgen sinh cho 2 target; quyết định commit sẵn (Q4) ghi vào báo cáo. Ghi `cargo:warning` nguồn đã chọn.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SPKRAW-004 (layout tests bindgen xanh trên cả 2 target; `dumpbin /dependents` có DLL LibRaw)
- **DoD:**
  - [~] Build xanh với `LIBRAW_DIR` (A/B trên Windows local), vendored (WSL + Windows); `LIBRAW_NO_VENDOR=1` (WSL) chưa chạy — thiếu `pkg-config`/`libraw-dev` (verification §2.4)
  - [x] Số hàm/kiểu trong bindings ghi vào báo cáo
- **Trạng thái:** Done (PR #88)

## T-F01-05 — Example `decode_report` + xử lý file hỏng
- **Refs:** REQ-F01-05, REQ-F01-07, AC-F01-05, AC-F01-06
- **Depends:** T-F01-01, T-F01-04, T-F01-06
- **Files (phạm vi được sửa):** `crates/literaw-raw-sys/examples/decode_report.rs`
- **Mô tả:** Đọc MANIFEST, giải mã từng file `--repeat N`, xuất JSON theo `contracts/decode-report.schema.json` (chỉ tên file, không đường dẫn đầy đủ). File hỏng → `status:error` + `libraw_code`. Đo `open_buffer`/`unpack` (median/p95), peak RSS.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SPKRAW-007 (file cắt cụt + 0 byte → JSON error, exit 0)
- **DoD:**
  - [ ] JSON Win + Linux validate schema
  - [ ] Không panic (chạy với `RUST_BACKTRACE=1`, log sạch)
- **Trạng thái:** Todo

## T-F01-06 — Schema + example `compare_decode_report`
- **Refs:** REQ-F01-06, AC-F01-05
- **Depends:** —
- **Files (phạm vi được sửa):** `crates/literaw-raw-sys/examples/compare_decode_report.rs`, `crates/literaw-raw-sys/tests/compare_report.rs`, `testdata/spike-f01/schema/decode-report.schema.json`
- **Mô tả:** So sánh 2 báo cáo theo danh sách trường lõi (AC-F01-05); bỏ qua `timing_ms`, `peak_rss_mb`, `platform`. Xuất danh sách khác biệt; exit ≠ 0 nếu có `XPLAT_MISMATCH`.
- **Routing:** model=haiku · effort=low · agent=test-writer (logic so sánh ≤ 150 dòng; Sonnet nếu vượt)
- **Test trước:** TC-UNIT-SPKRAW-001 (2 JSON giống → 0; đổi `black` → báo đúng trường)
- **DoD:**
  - [x] Unit test xanh
- **Trạng thái:** Done (PR #25)

## T-F01-07 — Probe `cargo xwin` (D1 nguồn, D2 prebuilt)
- **Refs:** REQ-F01-09, AC-F01-08
- **Depends:** T-F01-05
- **Files (phạm vi được sửa):** `docs/07-engineering/02_DEV_ENV_WSL.md` (chỉ bản nháp đề xuất trong báo cáo, không sửa doc ở spike), `specs/features/SPEC-F01-spike-libraw-build/verification.md`
- **Mô tả:** Thử D2 (`LIBRAW_PREBUILT` từ artifact) trước; D1 (clang-cl biên dịch nguồn) time-box 2 giờ. Chạy `.exe` trên Windows với 1 file, so JSON với CI.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; chạy `.exe` trên Windows: human (TL)
- **Test trước:** TC-INT-SPKRAW-009
- **DoD:**
  - [ ] Kết luận D1/D2 có bằng chứng (log, JSON)
- **Trạng thái:** Todo

## T-F01-08 — Checklist license LibRaw + phụ thuộc build
- **Refs:** REQ-F01-08, AC-F01-07, Constitution 8.2
- **Depends:** —
- **Files (phạm vi được sửa):** `specs/features/SPEC-F01-spike-libraw-build/license-obligations.md`
- **Mô tả:** Liệt kê nghĩa vụ LGPL-2.1 (DLL thay được, notice, cung cấp nguồn/offer, cho phép relink) và CDDL-1.0 (notice, nguồn file CDDL đã sửa); xác minh license bindgen/cc/vcpkg/CMake wrapper (chỉ build-time) để đề xuất thêm BOM.
- **Routing:** model=haiku · effort=low (soạn) → **Opus review** → Legal (human) ký
- **Test trước:** —
- **DoD:**
  - [x] Legal đọc và ghi ý kiến (hoặc ghi "chờ" vào Q2) — đã ghi trạng thái chờ Legal ký (Q2 / V-Q2) trong `license-obligations.md`
- **Trạng thái:** Done (PR #59)

## T-F01-09 — Ma trận quyết định, báo cáo, ADR-011 (đề xuất), cập nhật RISK-001
- **Refs:** REQ-F01-01, REQ-F01-10, AC-F01-01
- **Depends:** T-F01-05, T-F01-07, T-F01-08
- **Files (phạm vi được sửa):** `specs/features/SPEC-F01-spike-libraw-build/verification.md`, `specs/features/SPEC-F01-spike-libraw-build/report.md`, `docs/04-architecture/adr/ADR-011-libraw-build-route.md` (status `proposed`, template `specs/_templates/adr.md`), `docs/01-pm/05_RISK_BLOCKER_REGISTER.md` (dòng RISK-001)
- **Mô tả:** Điền ma trận plan §2.6 bằng số đo thật; trả lời SQ1–SQ5; Go/No-Go; nếu No-Go → đề xuất kéo IMP-RAW-004 (rawler) lên S1 và báo PM. ADR nêu: route chính, route dev, link động, phiên bản, bindings commit/regen, OpenMP; ghi rõ mâu thuẫn ADR-004 được giải quyết thế nào.
- **Routing:** model=opus · effort=high · agent=spec-writer; duyệt: Tech Lead (human)
- **Test trước:** —
- **DoD:**
  - [ ] Mọi ô ma trận có số hoặc "không kết luận (time-box)"
  - [ ] PR tài liệu vào `main` chỉ gồm báo cáo/ADR/RISK (không mã spike)
- **Trạng thái:** Todo
