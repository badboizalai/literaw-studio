---
id: TASKS-D02
spec: SPEC-D02
status: Draft
---
# Tasks — SPEC-D02

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** Pester/CI xanh; `speclint ci-lint` xanh; không secret/PFX trong diff (gitleaks); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved. Thay đổi `tools/sign/**` và `.github/workflows/release.yml` cần review của Release Engineer + Tech Lead (CODEOWNERS).

Đồ thị: `01 → 02 → {03, 04}`; `{03, 04} → 05 → 06`; `05 → 07`; `00 (human) → 08`; `{06, 07, 08} → 09`. IMP liên quan: IMP-PKG-003, IMP-PKG-004.

## T-D02-00 — Đăng ký dịch vụ ký / chứng chỉ, cấu hình OIDC (việc người)
- **Refs:** REQ-D02-03, REQ-D02-14, BLK-003, BLK-004, Q-D02-01
- **Depends:** —
- **Files (phạm vi được sửa):** cài đặt Azure + GitHub (không phải file); `packaging/signing-policy.json` (subject/thumbprint thật, qua PR)
- **Mô tả:** Theo quyết định Q-18: tạo tài khoản Azure Trusted Signing + certificate profile **hoặc** mua chứng chỉ OV/EV trên Key Vault Premium; tạo app registration + federated credential (subject `repo:<org>/<repo>:environment:production`), gán vai trò signer tối thiểu; đặt biến repo `SIGNING_PROVIDER`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `SIGNING_ENDPOINT`, `SIGNING_ACCOUNT`, `SIGNING_PROFILE` (không phải secret).
- **Routing:** model=human · agent=— (Release Engineer + PO)
- **Test trước:** —
- **DoD:** BLK-004 đóng; `signing-health` chạy xanh lần đầu.
- **Trạng thái:** Todo

## T-D02-01 — Spike: `signCommand` của Tauri 2.x gọi cho những tệp nào
- **Refs:** REQ-D02-01, DEC-131
- **Depends:** SPEC-D01
- **Files:** `specs/features/SPEC-D02-code-signing/verification.md` (§6 ghi kết quả)
- **Mô tả:** Với `signCommand` là script ghi log tên tệp, chạy `tauri build` NSIS trên `windows-latest`; liệt kê tệp được gọi ký (exe, uninstaller, plugin NSIS, installer). Time-box 0,5 ngày.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** —
- **DoD:** Danh sách tệp + phiên bản Tauri ghi trong verification §6.
- **Trạng thái:** Todo

## T-D02-02 — `sign.ps1` + provider `none` + retry TSA + Pester
- **Refs:** REQ-D02-02, REQ-D02-04, REQ-D02-05, REQ-D02-06, AC-D02-03, `contracts/sign-cli.md`
- **Depends:** T-D02-01
- **Files:** `tools/sign/sign.ps1`, `tools/sign/providers/none.ps1`, `tools/sign/tests/sign.Tests.ps1`, `packaging/signing-policy.json`
- **Mô tả:** Dispatch provider, idempotent, từ chối ký lại vendor (mã 5), retry/backoff TSA, log JSONL, mask biến nhạy cảm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIGN-001
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D02-03 — Provider `azure-trusted-signing` và `keyvault-cert`
- **Refs:** REQ-D02-02, REQ-D02-03
- **Depends:** T-D02-02
- **Files:** `tools/sign/providers/azure-trusted-signing.ps1`, `tools/sign/providers/keyvault-cert.ps1`, `tools/sign/README.md`
- **Mô tả:** Trusted Signing: `signtool sign /fd SHA256 /tr <tsa> /td SHA256 /dlib Azure.CodeSigning.Dlib.dll /dmdf metadata.json` (phiên bản dlib ghim + sha256); Key Vault: `AzureSignTool sign -kvu -kvc -kvm` (managed identity/OIDC). Không chứa giá trị thật.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIGN-001 (dispatch với provider giả lập lệnh)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D02-04 — `verify.ps1` + `signing-report.json`
- **Refs:** REQ-D02-06, REQ-D02-07, REQ-D02-09, REQ-D02-12, REQ-D02-14, AC-D02-04, AC-D02-05, AC-D02-06, AC-D02-09, `contracts/signing-report.schema.json`
- **Depends:** T-D02-02
- **Files:** `tools/sign/verify.ps1`, `tools/sign/tests/verify.Tests.ps1`, `packaging/signing-report.schema.json`
- **Mô tả:** Giải nén payload (7-Zip) + portable; duyệt mọi PE; `signtool verify /pa /tw /v` + `Get-AuthenticodeSignature`; so allowlist; kiểm `bundle.publisher`; `minisign -V` cho `.sig`; mã lỗi ổn định.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SIGN-002
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D02-05 — Integration với chứng chỉ test tự cấp
- **Refs:** AC-D02-01, AC-D02-04, AC-D02-05, AC-D02-06
- **Depends:** T-D02-03, T-D02-04
- **Files:** `.github/workflows/sign-selftest.yml`, `tools/sign/providers/selfsigned-test.ps1` (chỉ test; `sign.ps1` từ chối provider này khi `GITHUB_REF` là tag), `tools/sign/tests/fixtures/*`
- **Mô tả:** Build NSIS nhỏ (smoke), ký bằng chứng chỉ test, verify với allowlist test; 4 ca cố ý lỗi phải đỏ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SIGN-001, TC-INT-SIGN-002, TC-INT-SIGN-004, TC-INT-SIGN-005
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; link run trong verification.
- **Trạng thái:** Todo

## T-D02-06 — Chèn bước ký + job `verify-signatures` vào `release.yml`
- **Refs:** REQ-D02-01, REQ-D02-04, REQ-D02-08, REQ-D02-10, AC-D02-02, AC-D02-07, `contracts/ci/sign-steps.yml`, `contracts/ci/verify-signatures.yml`
- **Depends:** T-D02-05, SPEC-D01
- **Files:** `.github/workflows/release.yml`, `crates/literaw-app/tauri.release.conf.json` (`signCommand`), `scripts/stage-runtime.ps1` (gọi ký DLL "ours"), `tools/sign/policy-for-ref.ps1`, `scripts/collect-setup.ps1`, `.github/CODEOWNERS`
- **Mô tả:** `publish` `needs: verify-signatures`; chặn publish với `SIGNING_PROVIDER=none` trên mọi kênh, kể cả beta kín. Build `UNSIGNED` có hậu tố `-unsigned`, chỉ dùng để phát triển cục bộ hoặc lưu làm artefact CI nội bộ; chặn đường đưa lên updater và gửi tester.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SIGN-003, TC-INT-SIGN-006
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D02-07 — Workflow `signing-health` (hằng tuần)
- **Việc người:** QA/Release Engineer cấu hình tài khoản, OIDC và kiểm lịch với provider thật sau khi BLK-004 đóng.
- **Refs:** REQ-D02-11, AC-D02-08
- **Depends:** T-D02-05
- **Files:** `.github/workflows/signing-health.yml`, `tools/sign/health.ps1`
- **Mô tả:** OIDC login → ký + verify tệp mẫu → kiểm hạn chứng chỉ (Key Vault) → mở/cập nhật issue khi lỗi hoặc ≤ 45 ngày.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-SIGN-007
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D02-08 — Mục sổ tay SmartScreen và kiểm chữ ký
- **Refs:** REQ-D02-10, REQ-D02-13
- **Depends:** T-D02-00
- **Files:** `docs/05-ux/user-guide/vi/12-cau-hoi-thuong-gap.md`, `docs/05-ux/user-guide/en/12-cau-hoi-thuong-gap.md` (heading `#smartscreen`)
- **Mô tả:** Mọi bản gửi tester, kể cả beta kín, phải ký. Hướng dẫn kiểm tra nhà phát hành trong Properties → Digital Signatures, đối chiếu SHA256 và xử lý cảnh báo SmartScreen.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** —
- **DoD:** DoD chung; người bản ngữ duyệt vi; guide anchor tồn tại (E2E deep-link U06).
- **Trạng thái:** Todo

## T-D02-09 — RC đầu tiên: ký thật, SmartScreen/AV thủ công, ký verification
- **Refs:** REQ-D02-13, AC-D02-01, AC-D02-10
- **Depends:** T-D02-06, T-D02-07, T-D02-08
- **Files:** `specs/features/SPEC-D02-code-signing/verification.md`
- **Mô tả:** Tag RC với provider thật; tải `signing-report.json`; kiểm SmartScreen, Defender, Kaspersky, BKAV, Avast trên VM Win11 sạch; nộp mẫu nếu bị nhận nhầm.
- **Routing:** model=human · agent=— (QA/Release Engineer)
- **Test trước:** —
- **DoD:** Verification §1–§2 điền đủ; 0 tệp PE "ours" thiếu chữ ký.
- **Trạng thái:** Todo
