---
id: TASKS-D04
spec: SPEC-D04
status: Draft
---
# Tasks — SPEC-D04

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en cho chuỗi UI; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep; **không commit khóa riêng** (chỉ khóa test `kt`).

Đồ thị: `01 → 02 → {03, 04, 05}`; `04 → 06 → 07`; `05 → 06`; `08 → 09`; `{06, 09} → 10`; `{03, 07} → 11`; `12` độc lập; tất cả → 13. IMP liên quan: IMP-LIC-001, IMP-LIC-002, IMP-LIC-003.

## T-D04-01 — Test vector + proptest cho định dạng/xác minh (test trước)
- **Refs:** REQ-D04-01, REQ-D04-02, REQ-D04-03, AC-D04-01, AC-D04-02, `contracts/test-vectors.md`
- **Depends:** SPEC-F00
- **Files:** `crates/literaw-license/Cargo.toml`, `crates/literaw-license/tests/vectors.rs`, `crates/literaw-license/tests/tamper.rs`, `crates/literaw-license/testdata/*`, `Cargo.toml` (workspace member)
- **Mô tả:** Viết test đỏ: vector RFC 8032 TEST 1–3, vector dự án (khóa `kt`), proptest lật bit 10 000 ca, JCS (đổi thứ tự khóa/khoảng trắng), trường lạ, kid lạ, `max_major`, small-order key. `verify` stub `unimplemented!`.
- **Routing:** model=sonnet · effort=high · agent=test-writer (Opus review)
- **Test trước:** TC-UNIT-LIC-001, TC-UNIT-LIC-002, TC-UNIT-LIC-003, TC-UNIT-LIC-004
- **DoD:** DoD chung (đầu tệp) + test biên dịch được, đỏ có chủ đích.
- **Trạng thái:** Done (PR #807)

## T-D04-02 — `format.rs` + `verify.rs` + KeyRing + JCS
- **Refs:** REQ-D04-01, REQ-D04-02, REQ-D04-03, REQ-D04-04, AC-D04-01, AC-D04-02, AC-D04-03
- **Depends:** T-D04-01
- **Files:** `crates/literaw-license/src/{lib.rs,format.rs,verify.rs,jcs.rs,error.rs}`, `crates/literaw-license/keys/*.pub`, `crates/literaw-license/tests/schema.rs`
- **Mô tả:** Hiện thực theo `contracts/license_types.rs`; `verify_strict`; canonicalizer nhỏ theo schema, không thêm `serde_jcs`; ưu tiên crate trong Cargo.lock và bổ sung BOM khi `cargo deny check` đạt; khóa `kt` sau feature `test-keys`; test schema `additionalProperties:false` + quét PII.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIC-001…005
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh; Opus review crypto.
- **Trạng thái:** Done (PR #815)

## T-D04-03 — `tools/license-issuer` (keygen, issue, crl, offline-respond)
- **Việc người:** Cấp key 1.0 và thao tác khóa thật do QA/Release Engineer thực hiện thủ công; test dùng khóa fixture.
- **Refs:** REQ-D04-04, REQ-D04-14, REQ-D04-21, AC-D04-03, AC-D04-13
- **Depends:** T-D04-02
- **Files:** `tools/license-issuer/**`, `Cargo.toml` (workspace member)
- **Mô tả:** CLI offline; khóa riêng từ tệp `age` hoặc PKCS#11 (feature); sổ phát hành `issuer-ledger.sqlite` ở đường dẫn ngoài repo (từ chối nếu nằm trong git worktree); từ chối đưa tên/email vào payload; không khóa → exit ≠ 0.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIC-005, TC-UNIT-LIC-011
- **DoD:** DoD chung (đầu tệp) + README runbook ngắn trong `tools/license-issuer/README.md`.
- **Trạng thái:** Todo

## T-D04-04 — Trial store (file + registry + HMAC + clock) + state machine + ExportPolicy
- **Refs:** REQ-D04-05, REQ-D04-06, REQ-D04-07, REQ-D04-08, AC-D04-04, AC-D04-05
- **Depends:** T-D04-02
- **Files:** `crates/literaw-license/src/{trial.rs,state.rs}`, tests
- **Mô tả:** Trait `KvStore` + `Clock` để test trên Linux; chống tua lùi 48 h; `ExportPolicy` theo REQ-D04-08: cùng watermark cho `trial_expired` và `revoked`, không giới hạn độ phân giải.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIC-006, TC-UNIT-LIC-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D04-05 — `activation.rs`: machine_hash, token, codec LRQ1/LRA1, CRL
- **Refs:** REQ-D04-11, REQ-D04-14, REQ-D04-16, REQ-D04-17, AC-D04-07, AC-D04-09, AC-D04-11
- **Depends:** T-D04-02
- **Files:** `crates/literaw-license/src/{activation.rs,crl.rs}`, tests
- **Mô tả:** LRQ1 theo plan §2.5, đúng 88 ký tự (trần 96), đủ 130 bit `machine_hash`, kiểm nhóm 5, bit đệm và CRC-16/CCITT-FALSE. HMAC-SHA256 theo DEC-138; token verify theo `akid`; CRL verify + lookup.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIC-008, TC-UNIT-LIC-009, TC-UNIT-LIC-010
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #819)

## T-D04-06 — Glue `literaw-app::license`: lưu tệp nguyên tử, DPAPI, registry, commands `lic_*`
- **Refs:** REQ-D04-05, REQ-D04-09, REQ-D04-18, AC-D04-04, AC-D04-06, spec §7
- **Depends:** T-D04-04, T-D04-05, SPEC-F04 T-F04-04
- **Files:** `crates/literaw-app/src/license/{mod.rs,store.rs,commands.rs}`, `crates/literaw-app/tests/license_local.rs`
- **Mô tả:** `KvStore` Windows (registry HKCU, DPAPI qua crate `windows`), ghi temp + rename; commands `lic_get_status`, `lic_activate_text/file`, `lic_offline_request/complete`; event `app://license-changed`; span `license.load`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIC-001, TC-INT-LIC-003, TC-PERF-LIC-001
- **DoD:** DoD chung (đầu tệp) + chạy trên `windows-latest`.
- **Trạng thái:** Todo

## T-D04-07 — Net client: `lic_activate_online`, `lic_deactivate`, CRL fetch
- **Việc người:** Cấu hình domain thật cần QA/Release Engineer và BLK-003.
- **Refs:** REQ-D04-10, REQ-D04-12, REQ-D04-13, REQ-D04-15, REQ-D04-17, AC-D04-07, AC-D04-08, AC-D04-11
- **Depends:** T-D04-06
- **Files:** `crates/literaw-app/src/license/net.rs`, `crates/literaw-app/tests/license_net.rs`
- **Mô tả:** Qua `literaw-app::net` (allowlist host `api.<domain>` từ `config/<env>.toml`, timeout 10 s, tôn trọng Air-gapped); body đúng 3 trường; ánh xạ lỗi theo OpenAPI; CRL theo lịch update check.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIC-004, TC-INT-LIC-005, TC-INT-LIC-008
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D04-08 — Worker `license`: activate/deactivate/crl + D1 schema + Miniflare tests
- **Việc người:** Triển khai Worker/D1 và cấu hình secret thật do QA/Release Engineer sau cổng §10; Miniflare dùng fixture.
- **Refs:** REQ-D04-19, REQ-D04-20, AC-D04-10, AC-D04-12, `contracts/activation-api.openapi.yaml`, `contracts/worker-d1.sql`
- **Depends:** T-D04-01 (dùng chung vector)
- **Files:** `workers/license/{src/**,schema.sql,package.json,wrangler.toml,vitest.config.ts,test/**}`
- **Mô tả:** Spike 0,5 ngày Ed25519 WebCrypto trong Workers (ghi kết quả vào PR); rate limit trong bộ nhớ (Durable Object không dùng ở 1.0); không log IP/UA/body.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (TS)
- **Test trước:** TC-INT-LIC-007, TC-INT-LIC-009, TC-PERF-LIC-002
- **DoD:** DoD chung (đầu tệp) + `pnpm --filter workers-license test` xanh.
- **Trạng thái:** Todo

## T-D04-09 — Worker `/v1/activate-offline` (dùng cho support)
- **Việc người:** QA/Release Engineer đặt token support thật sau cổng §10.
- **Refs:** REQ-D04-14, AC-D04-09
- **Depends:** T-D04-08
- **Files:** `workers/license/src/offline.ts`, `workers/license/test/offline.test.ts`
- **Mô tả:** Kiểm định dạng LRQ1 đúng 88 ký tự (trần 96) theo OpenAPI và CRC theo plan §2.5 trước khi ghi slot. Nhận kèm license, trả `LRA1-…` và yêu cầu header `Authorization` token support (secret Worker).
- **Routing:** model=haiku · effort=low · agent=implementer-rust (TS)
- **Test trước:** TC-INT-LIC-006 (phần server)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D04-10 — UI: Cài đặt → Giấy phép, banner dùng thử, kích hoạt offline + i18n
- **Refs:** REQ-D04-12, REQ-D04-23, AC-D04-14, spec §6
- **Depends:** T-D04-06, T-D04-09, SPEC-F05 T-F05-06, SPEC-F05 T-F05-12
- **Files:** `ui/src/lib/license/{LicensePanel.svelte,TrialBanner.svelte,OfflineActivation.svelte}`, `locales/vi.json`, `locales/en.json`, `ui/tests/license/*.test.ts`
- **Mô tả:** Panel trạng thái + nhập key/tệp + online/offline/deactivate; banner `role="status"`; định dạng ngày theo locale; tool-leaf 4 trường.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui (nội dung vi: i18n-translator + BA duyệt)
- **Test trước:** Vitest: banner ẩn trong ngày sau khi đóng; nút online ẩn khi Air-gapped
- **DoD:** DoD chung (đầu tệp) + `pnpm i18n:check` xanh.
- **Trạng thái:** Todo

## T-D04-11 — Hook `ExportPolicy` vào xuất (P12) + test xuất khi hết dùng thử
- **Refs:** REQ-D04-07, REQ-D04-08, AC-D04-05
- **Depends:** T-D04-04, T-D04-06
- **Files:** `crates/literaw-app/src/commands/export.rs` (gọi `export_policy()` khi `exp_start`), `crates/literaw-app/tests/license_export.rs`
- **Mô tả:** Truyền `ExportPolicy` vào job xuất; P12 vẽ watermark theo `WatermarkSpec` (nếu P12 chưa có hook → task Blocked, mở câu hỏi P12).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIC-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D04-12 — Secret scan: gitleaks + rule tiền tố khóa trong CI
- **Refs:** REQ-D04-22, AC-D04-13
- **Depends:** SPEC-F00 T-F00-05
- **Files:** `.gitleaks.toml`, `.github/workflows/pr.yml` (bước `secrets`), `tools/ci/scan-artifacts.sh`
- **Mô tả:** Rule regex `LRSK1-[A-Z0-9]{20,}` + khóa age; quét repo, bundle Worker, artefact release.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-LIC-010 (fixture có khóa giả → fail)
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #805) — TC-INT-LIC-010 chưa chạy cục bộ, chờ job CI `secrets`

## T-D04-13 — E2E + verification + RTM
- **Việc người:** QA/Release Engineer thực hiện checklist tamper và kiểm ứng viên phát hành.
- **Refs:** mọi AC-D04-*
- **Depends:** T-D04-07, T-D04-10, T-D04-11, T-D04-12
- **Files:** `ui/e2e/license.spec.ts`, `specs/features/SPEC-D04-license-trial-activation/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** E2E banner/nhập license; checklist tamper (IMP-QA-008); điền verification.
- **Routing:** model=sonnet · effort=low · agent=test-writer
- **Test trước:** TC-E2E-LIC-001
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian
