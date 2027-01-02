---
id: PLAN-D02
spec: SPEC-D02
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D02

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 12.3 Ký số cập nhật/installer | Đạt theo thiết kế | Authenticode → minisign. Mọi build phân phối ngoài nhóm phát triển, kể cả beta kín, phải ký. Provider `none` chặn publish trên mọi kênh. |
| 8.1 License/phân phối | Đạt | Không ký lại binary vendor; giữ chữ ký Microsoft |
| 1.x Riêng tư | Không áp dụng | Không có dữ liệu người dùng |
| 13.3 Quyết định lớn ghi ADR | Đã ghi | Provider qua cấu hình (DEC-180, Q-18); ADR-009 ghi phương án Key Vault HSM thay thế |
| Bảo mật secret (06_ENVIRONMENTS_SECRETS) | Đạt | OIDC, environment `production`, tag protection; không PFX/secret dài hạn |

## 2. Thiết kế
### 2.1 Vị trí mã
```
tools/sign/
  sign.ps1              # điểm vào duy nhất: provider dispatch, retry TSA, ghi log JSONL
  verify.ps1            # verify 1 thư mục/tệp theo signing-policy.json → signing-report.json
  providers/
    azure-trusted-signing.ps1   # signtool + Azure.CodeSigning.Dlib + metadata.json (endpoint, account, profile)
    keyvault-cert.ps1           # AzureSignTool (Key Vault HSM, OV/EV)
    none.ps1                    # no-op, ghi "unsigned"
  tests/*.Tests.ps1     # Pester: retry TSA, policy match, report schema
packaging/signing-policy.json   # chép từ contracts/signing-policy.json
.github/workflows/release.yml   # chèn sign-steps (D01 sở hữu khung)
.github/workflows/signing-health.yml
```

### 2.2 Thứ tự ký (DEC-131)
```mermaid
sequenceDiagram
  participant S as stage-runtime.ps1 (D01)
  participant G as sign.ps1
  participant T as tauri build (NSIS)
  participant V as verify-signatures (runner mới)
  participant M as minisign (D03)
  S->>G: ký libraw.dll, libz.dll, jpeg62.dll (sign: ours)
  T->>G: signCommand: literaw-studio.exe
  T->>G: signCommand: uninstall.exe (+ plugin NSIS nếu Tauri ký)
  T->>G: signCommand: *-setup.exe (cuối cùng)
  Note over T: bản offline: lặp lại với tauri.offline.conf.json
  M->>M: tauri signer sign *-setup.exe → .sig (sau Authenticode)
  V->>V: signtool verify /pa /tw + Get-AuthenticodeSignature (mọi PE trong payload + portable)
  V->>V: subject/thumbprint ∈ allowlist; vendor DLL giữ chữ ký Microsoft
  V->>V: minisign -V *-setup.exe.sig (thứ tự đúng)
  V-->>V: signing-report.json → điều kiện cho job publish
```
- Portable zip tạo **sau** khi exe/DLL đã ký (D01 plan §2.2) để binary trùng sha256 với payload.
- `check-bundle` (D01) so sha256 từ payload đã ký; `stage-runtime` ghi lại sha256 sau ký vào `dist/staged.json`.

### 2.3 `sign.ps1`
- Tham số: `-File <path>` (Tauri truyền `%1`), `-Provider` (mặc định `$env:SIGNING_PROVIDER`), `-Description "LiteRAW Studio"`, `-DescriptionUrl`.
- Bỏ qua tệp đã có chữ ký hợp lệ của chính ta (idempotent — Tauri có thể gọi lại); **từ chối** ký tệp có chữ ký vendor (mã 5).
- Retry TSA: danh sách `tsa[]` trong policy; mỗi TSA 3 lần, backoff 2/4/8 s; ghi `{file, tsa, attempt, ok}` vào `dist/sign-log.jsonl`.
- Không in token/thông tin xác thực; `Set-PSDebug -Off`; mask mọi biến `AZURE_*` bằng `::add-mask::`.

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Azure Trusted Signing + OIDC (ưu tiên, 01_CI_CD §4) | Chi phí thấp, không quản lý khoá; cần pháp nhân đủ điều kiện (Q-18) |
| Chứng chỉ OV/EV trên Azure Key Vault Premium (HSM) + AzureSignTool | Dự phòng; chứng chỉ code signing mới bắt buộc lưu trên HSM; vẫn chạy được trên runner GitHub |
| USB token EV + runner self-hosted | Loại: rủi ro runner self-hosted (01_CI_CD §8), bus-factor, không tái lập |
| DigiCert KeyLocker/SSL.com eSigner | Tương đương phương án Key Vault; giữ làm phương án C nếu CA chọn được không hỗ trợ Key Vault |
| PFX trong GitHub secret | Loại: trái REQ-D02-03 và chuẩn CA/B (khoá phải ở HSM) |
| `azure/trusted-signing-action` ký cả thư mục sau build | Loại cho exe/DLL bên trong (không ký được payload đã nén); chỉ dùng được cho setup.exe — thay bằng `signCommand` thống nhất |

## 3. Contracts
- `contracts/signing-policy.json`, `contracts/sign-cli.md`, `contracts/signing-report.schema.json`, `contracts/ci/sign-steps.yml`, `contracts/ci/verify-signatures.yml`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Pester, chạy trên CI Windows không secret) | Retry/backoff TSA với TSA giả (HTTP server cục bộ trả 503); chọn provider; từ chối ký lại vendor | TC-UNIT-SIGN-001 |
| Unit | `verify.ps1` sinh report hợp lệ schema; phân loại lỗi `NotSigned`/`SIGNER_NOT_ALLOWED`/`PUBLISHER_MISMATCH`/`SIG_ORDER` | TC-UNIT-SIGN-002 |
| Integration (chứng chỉ test tự cấp, không secret) | Toàn chuỗi build → ký (provider `selfsigned-test` chỉ trong test) → verify với allowlist test; ca cố ý lỗi (bỏ ký DLL, sai subject, `.sig` trước Authenticode, portable lệch) | TC-INT-SIGN-001, TC-INT-SIGN-002, TC-INT-SIGN-004, TC-INT-SIGN-005 |
| Integration (cấu hình) | PR/fork/nightly không ký; OIDC từ nhánh không phải tag bị từ chối; chặn publish với `none` trên mọi kênh, kể cả beta kín; build `UNSIGNED` không đến updater hay tester | TC-INT-SIGN-003, TC-INT-SIGN-006 |
| Integration (lịch) | `signing-health` với provider giả lập hạn chứng chỉ | TC-INT-SIGN-007 |
| E2E thủ công | SmartScreen/Defender/AV trên VM Win11 sạch, tải qua trình duyệt | TC-E2E-SIGN-001 |
Chứng chỉ test: tạo bằng `New-SelfSignedCertificate` trong job, import vào `CurrentUser\Root` của runner tạm — **chỉ** trong test, không bao giờ trong `release.yml`.

## 5. Rollout
- S8 (sau khi duyệt đặc tả): `sign.ps1` + `verify.ps1` + test bằng chứng chỉ tự cấp; `verify-signatures` chạy ở chế độ báo cáo trên nightly (provider `none` ⇒ chỉ kiểm vendor + báo `UNSIGNED`).
- S9 (Beta): bật provider thật trên tag sau khi đóng cổng spec §10. Trước khi phân phối bất kỳ bản nào, kể cả beta kín, `publish` phải qua `verify-signatures`; tag protection `v*` và environment `production` có reviewer.
- Đổi provider sau này (vd. Trusted Signing → Key Vault): chỉ đổi biến `SIGNING_PROVIDER` + allowlist subject trong policy (PR có review Release Engineer + Tech Lead); updater (minisign) không bị ảnh hưởng.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Không đủ điều kiện Azure Trusted Signing | Cao | Q-18 sớm; phương án Key Vault cert sẵn trong `sign.ps1` |
| TSA chập chờn làm fail release | TB | Retry + ≥ 2 TSA; chạy lại job an toàn (ký idempotent) |
| `signCommand` của Tauri không gọi cho mọi tệp mong muốn (plugin NSIS) | TB | Spike 0,5 ngày (T-D02-01); verify bắt mọi PE thiếu chữ ký |
| Lộ quyền ký qua workflow bị sửa | Cao | OIDC subject ràng buộc tag + environment; CODEOWNERS cho `.github/workflows/**`, `tools/sign/**` |
| SmartScreen vẫn cảnh báo | TB | Giữ nhà phát hành ổn định; nộp mẫu Microsoft; hướng dẫn sổ tay |
