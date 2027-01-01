---
id: TASKS-D07
spec: SPEC-D07
status: Active
---
# Tasks — SPEC-D07

Mỗi task một PR. **DoD chung:** test xanh; fmt + clippy `-D warnings` khi sửa Rust; i18n vi/en khi sửa UI; cập nhật RTM và `verification.md`; `cargo deny check` khi thêm dependency.

Đồ thị nội bộ: `01 → 02 → {03, 04} → 05 → {06, 07}; {06, 07} → 08 → 09`. IMP-SEC-004, IMP-PKG-002.

## T-D07-01 — Xác minh đầu vào Cargo, pnpm và Vite
- **Refs:** REQ-D07-01, REQ-D07-02, REQ-D07-09, REQ-D07-15
- **Depends:** T-F00-03, T-F00-04
- **Files:** `tools/notices/tests/fixtures/mini-workspace/**`
- **Mô tả:** Ghi fixture graph Cargo/npm của target release, metadata license thực tế và dấu vết runtime Svelte trong Vite bundle; xác minh và ghim công cụ CI-only khi tích hợp.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** Fixture cho TC-UNIT-SBOM-001, TC-UNIT-SBOM-008, gồm gói dev-only và gói khai báo dev có mã trong bundle.
- **DoD:** Fixture phản ánh pnpm workspace và Windows release; ghi các phiên bản đã kiểm trong PR.
- **Trạng thái:** Done (PR #661)

## T-D07-02 — Fixture và test check/generate
- **Refs:** AC-D07-01, AC-D07-02, AC-D07-03, AC-D07-12
- **Depends:** T-D07-01
- **Files:** `Cargo.toml`, `Cargo.lock`, `tools/notices/Cargo.toml`, `tools/notices/src/main.rs`, `tools/notices/tests/**`
- **Mô tả:** Khung CLI và fixture Cargo/npm, DLL, font, model; có biến thể GPL/UNLICENSED/thiếu SPDX/model NC.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-UNIT-SBOM-001, TC-UNIT-SBOM-002, TC-UNIT-SBOM-003, TC-UNIT-SBOM-008
- **DoD:** Ghi kết quả tái hiện thiếu chức năng; chưa bật gate PR.
- **Trạng thái:** Done (PR #667)

## T-D07-03 — Thu nguồn, chuẩn hóa và kiểm policy
- **Refs:** REQ-D07-01, REQ-D07-02, REQ-D07-03, REQ-D07-04, REQ-D07-15
- **Depends:** T-D07-02, T-M02-01
- **Files:** `Cargo.lock`, `tools/notices/Cargo.toml`, `tools/notices/src/{main.rs,model.rs,policy.rs,sources/*.rs}`, `tools/notices/tests/**`, `ui/vite.config.ts`
- **Mô tả:** Đọc bốn nguồn, policy theo từng nguồn, dùng gate `speclint models --profile release`. Xác định module npm phân phối từ đầu ra Vite và đồ thị đã khóa.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SBOM-001, TC-UNIT-SBOM-002, TC-UNIT-SBOM-003, TC-UNIT-SBOM-008
- **DoD:** Test xanh, gói runtime khai báo dev cũng qua gate npm.
- **Trạng thái:** Done (PR #670)

## T-D07-04 — Manifest bundle và văn bản license
- **Refs:** AC-D07-03, AC-D07-05, `contracts/THIRD_PARTY.example.toml`
- **Depends:** T-D07-02, T-F01-08, T-D01-01
- **Files:** `third_party/THIRD_PARTY.toml`, `third_party/first_party.toml`, `third_party/licenses/**`, `third_party/libraw-notices/{SOURCE-OFFER.txt,REPLACE_DLL.md}`, `tools/notices/tests/**`
- **Mô tả:** Khai báo đúng tệp theo D01. Ghim hash binary vendor, chỉ ghi `signed-stage` cho DLL do dự án build/ký. Lấy văn bản license/attribution từ nguồn ghim. Ghi link gói nguồn tương ứng LibRaw 0.22.3 và cách thay DLL.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SBOM-003, TC-INT-SBOM-002
- **DoD:** Manifest khớp schema; bằng chứng duyệt từng mục trước khi dùng cho release.
- **Trạng thái:** Done (PR #714)

## T-D07-05 — Render notices, sinh và validate CycloneDX 1.6
- **Refs:** AC-D07-05, AC-D07-06, AC-D07-08, `contracts/notices.schema.json`, `contracts/sbom-profile.md`
- **Depends:** T-D07-03, T-D07-04
- **Files:** `Cargo.lock`, `tools/notices/Cargo.toml`, `tools/notices/src/{main.rs,render/*.rs,cyclonedx.rs}`, `tools/notices/schema/**`, `tools/notices/tests/**`, `THIRD_PARTY_NOTICES.md`
- **Mô tả:** HTML tĩnh không JS, escape dữ liệu; Markdown kiểm drift không timestamp; JSON/SBOM tất định theo profile và schema ghim; quét đường dẫn máy build.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-002, TC-INT-SBOM-003, TC-INT-SBOM-005
- **DoD:** Fixture đúng schema và byte giống nhau từ cùng đầu vào; sinh được bản Markdown kiểm drift.
- **Trạng thái:** Done (PR #719)

## T-D07-06 — Coverage trên payload NSIS và portable cuối
- **Refs:** REQ-D07-05, AC-D07-04, AC-D07-08
- **Depends:** T-D07-05, T-D01-06
- **Files:** `tools/notices/src/{main.rs,coverage.rs}`, `tools/notices/tests/**`
- **Mô tả:** Mỗi tệp có đúng một chủ sở hữu; báo thiếu/thừa/trùng. Đối chiếu hash từ manifest hoặc stage đã ký và model lock, theo biến thể D01.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-001
- **DoD:** Fixture qua kiểm tra dương/âm; T-D07-08 dùng cùng lệnh trên payload Windows thật.
- **Trạng thái:** Todo

## T-D07-07 — Màn hình offline qua menu Trợ giúp
- **Refs:** AC-D07-10, spec §6
- **Depends:** T-D07-05, T-U01-06, T-F05-12, T-U06-11
- **Files:** `ui/src/lib/help/OpenSourceLicenses.svelte`, `ui/src/lib/shell/{AppShell,MenuBar}.svelte`, `ui/public/licenses/**` (đầu ra sinh), `ui/vite.config.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/{00-gioi-thieu,12-cau-hoi-thuong-gap}.md`, `ui/tests/help/licenses.test.ts`, `e2e/help/{licenses,licenses-perf}.spec.ts`
- **Mô tả:** Lazy-load danh sách theo nhóm và toàn văn license từ asset cục bộ; dùng bàn phím được và hiển thị lỗi tải/parse qua locale. Thêm mục guide và kiểm anchor parity.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-SBOM-001, TC-PERF-SBOM-001
- **DoD:** Test, `pnpm i18n:check` và `pnpm guide:lint` xanh; đường menu hoạt động offline.
- **Trạng thái:** Done (PR #735)

## T-D07-08 — Gate PR và job SBOM trong release installer
- **Refs:** AC-D07-04, AC-D07-07, AC-D07-08, AC-D07-09, `contracts/sbom.workflow.yml`
- **Depends:** T-D07-06, T-D07-07, T-F00-05, T-D01-05, T-D01-09, T-D01-10, T-D01-11, T-D02-06, T-D03-11, T-D05-03
- **Files:** `.github/workflows/{pr,release}.yml`, `crates/literaw-app/tauri.conf*.json`, `crates/literaw-app/resources/licenses/**` (đầu ra sinh), `scripts/{stage-runtime,install-smoke,make-portable,write-checksums}.ps1`, `tools/notices/tests/**`
- **Mô tả:** Dùng pr `changes` và `pr-ok`. Sinh notices trước build; thu hash stage ký, kiểm payload cuối, validate SBOM và checksum trước publish. Đính gói nguồn LibRaw và SBOM trên GitHub/R2 cùng release installer.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SBOM-001, TC-INT-SBOM-004, TC-INT-SBOM-006
- **DoD:** Tag RC thử tái hiện ổn cả đường thành công và đường coverage thất bại chặn publish.
- **Trạng thái:** Todo

## T-D07-09 — Bằng chứng RC, Legal và RTM
- **Refs:** AC-D07-05, AC-D07-09, CHK-SEC-SBOM, CHK-LEG-LIC
- **Depends:** T-D07-08
- **Files:** `specs/features/SPEC-D07-notices-sbom/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Ghi chứng cứ mọi AC v1, ngân sách, duyệt Legal cho nguồn LibRaw, thay DLL, EULA, DirectML/ONNX Runtime và license model/asset thực tế.
- **Routing:** model=human · effort=low · agent=reviewer + Legal
- **Test trước:** TC-INT-SBOM-002, TC-PERF-SBOM-002
- **DoD:** Checklist có bằng chứng và chữ ký Legal trước khi phân phối bản RC/Beta ra ngoài.
- **Trạng thái:** Todo
