---
id: TASKS-D07
spec: SPEC-D07
status: Draft
---
# Tasks — SPEC-D07

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en cho chuỗi UI; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep.

Đồ thị: `01 → 02 → {03, 04}`; `{03, 04} → 05 → 06`; `05 → 07`; `06 → 08`; `{07, 08} → 09`. IMP liên quan: IMP-SEC-004, IMP-PKG-002.

## T-D07-01 — Spike công cụ nguồn (cargo-cyclonedx 1.6, cyclonedx-npm + pnpm) — timebox 0,5 ngày, không merge
- **Refs:** REQ-D07-01, REQ-D07-09, plan §6
- **Depends:** SPEC-F00 T-F00-04
- **Files:** nhánh `spike/d07-sbom` (kết quả ghi vào PR mô tả)
- **Mô tả:** Kiểm đầu ra 1.6, dependencies, scope dev; pnpm workspace `ui/`; quyết định tự ghi CycloneDX hay dùng đầu ra công cụ.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **DoD:** Bảng kết luận trong PR; không merge.
- **Trạng thái:** Todo

## T-D07-02 — Fixture mini-workspace + test check/generate (test trước)
- **Refs:** REQ-D07-01, REQ-D07-02, REQ-D07-03, REQ-D07-04, AC-D07-01, AC-D07-02, AC-D07-03
- **Depends:** T-D07-01
- **Files:** `tools/notices/Cargo.toml`, `tools/notices/tests/**`, `tools/notices/tests/fixtures/mini-workspace/**`, `Cargo.toml` (workspace member)
- **Mô tả:** 3 crate, 2 npm, 1 DLL, 1 font, 1 model; biến thể lỗi GPL/UNLICENSED/thiếu spdx/model NC. Stub `unimplemented!`.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-UNIT-SBOM-001, TC-UNIT-SBOM-002, TC-UNIT-SBOM-003
- **DoD:** DoD chung (đầu tệp) + test đỏ có chủ đích.
- **Trạng thái:** Todo

## T-D07-03 — `tools/notices`: nguồn + chuẩn hóa + policy + `check`
- **Refs:** REQ-D07-01, REQ-D07-02, REQ-D07-03, REQ-D07-04, `contracts/third-party.schema.json`
- **Depends:** T-D07-02
- **Files:** `tools/notices/src/{main.rs,model.rs,policy.rs,sources/*.rs}`
- **Mô tả:** Đọc 4 nguồn; allowlist hợp nhất; gate model đọc kết quả `speclint models` (không định nghĩa lại).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SBOM-001…003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D07-04 — `third_party/THIRD_PARTY.toml` + `first_party.toml` + văn bản license SPDX
- **Refs:** REQ-D07-04, REQ-D07-06, AC-D07-03, `contracts/THIRD_PARTY.example.toml`
- **Depends:** T-D07-02, SPEC-F01 (license-obligations)
- **Files:** `third_party/THIRD_PARTY.toml`, `third_party/first_party.toml`, `third_party/licenses/*.txt`, `third_party/LibRaw/{SOURCE_OFFER.md,REPLACE_DLL.md}`
- **Mô tả:** Mục LibRaw, ONNX Runtime, DirectML, libjpeg-turbo, zlib, lensfun DB, font, vcredist, WebView2 bootstrapper; sha256 lấy từ bundle CI.
- **Routing:** model=haiku · effort=low · agent=implementer-rust (Legal duyệt nội dung LibRaw)
- **Test trước:** TC-UNIT-SBOM-003
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D07-05 — Render notices (md/html/txt/json) + CycloneDX 1.6 + validate + tất định
- **Refs:** REQ-D07-06, REQ-D07-07, REQ-D07-09, REQ-D07-14, AC-D07-05, AC-D07-06, AC-D07-08, `contracts/notices.schema.json`, `contracts/sbom-profile.md`
- **Depends:** T-D07-03, T-D07-04
- **Files:** `tools/notices/src/{render/*.rs,cyclonedx.rs}`, `tools/notices/schema/*`, `THIRD_PARTY_NOTICES.md`
- **Mô tả:** HTML tĩnh không JS; serialNumber UUIDv5; `SOURCE_DATE_EPOCH`; validate schema vendored; quét đường dẫn tuyệt đối.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-003, TC-INT-SBOM-005
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D07-06 — `coverage` trên bundle NSIS/portable
- **Refs:** REQ-D07-05, AC-D07-04
- **Depends:** T-D07-05
- **Files:** `tools/notices/src/coverage.rs`, `tools/notices/tests/coverage.rs`
- **Mô tả:** Ánh xạ tệp ↔ component; so sha256; báo tệp thừa/thiếu.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-001
- **DoD:** DoD chung (đầu tệp) + chạy trên `windows-latest` với bundle từ job `win-nsis-smoke`.
- **Trạng thái:** Todo

## T-D07-07 — Màn hình Trợ giúp → Giấy phép mã nguồn mở + i18n
- **Refs:** REQ-D07-11, REQ-D07-12, AC-D07-10, spec §6
- **Depends:** T-D07-05, SPEC-F05 T-F05-12
- **Files:** `ui/src/lib/help/OpenSourceLicenses.svelte`, `crates/literaw-app/src/commands/licenses.rs` (`app_licenses_get`), `locales/vi.json`, `locales/en.json`, `ui/tests/help/licenses.test.ts`
- **Mô tả:** Danh sách nhóm, tìm không dấu (dùng `fold()` của U06 — DEC-102), xem văn bản; không mạng.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-E2E-SBOM-001, TC-PERF-SBOM-001
- **DoD:** DoD chung (đầu tệp) + `pnpm i18n:check` xanh.
- **Trạng thái:** Todo

## T-D07-08 — CI: job `notices` (PR, drift), `sbom` (release), nightly osv
- **Refs:** REQ-D07-08, REQ-D07-10, REQ-D07-13, AC-D07-07, AC-D07-09, AC-D07-11, `contracts/sbom.workflow.yml`
- **Depends:** T-D07-06, SPEC-F00 T-F00-05
- **Files:** `.github/workflows/pr.yml` (job `notices`), `.github/workflows/release.yml` (job `sbom`), `.github/workflows/nightly.yml` (job `sbom-osv`)
- **Mô tả:** Theo phác thảo; SBOM sau Authenticode, trước minisign; lỗi chặn publish.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-004, TC-INT-SBOM-006, TC-INT-SBOM-007
- **DoD:** DoD chung (đầu tệp) + chạy thử tag RC trên nhánh thử.
- **Trạng thái:** Todo

## T-D07-09 — Legal review notices RC + verification + RTM
- **Refs:** AC-D07-05, mọi AC-D07-*
- **Depends:** T-D07-07, T-D07-08
- **Files:** `specs/features/SPEC-D07-notices-sbom/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Legal duyệt notices bản RC (LibRaw, DirectML, model, font); tick CHK-SEC-SBOM, CHK-LEG-LIC; đo kích thước/thời gian.
- **Routing:** model=human · effort=low · agent=reviewer + Legal
- **Test trước:** TC-INT-SBOM-002, TC-PERF-SBOM-002
- **DoD:** DoD chung (đầu tệp) + chữ ký Legal.
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian
