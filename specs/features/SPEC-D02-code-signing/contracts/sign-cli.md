# Hợp đồng `tools/sign/sign.ps1` và `tools/sign/verify.ps1` (SPEC-D02)

## 1. `sign.ps1`
```
pwsh -NoProfile -File tools/sign/sign.ps1 -File <path> [-Provider <name>] [-Policy packaging/signing-policy.json]
```
| Tham số / biến | Bắt buộc | Ghi chú |
|---|---|---|
| `-File` | có | Tauri `signCommand` truyền `%1`; đường dẫn Unicode/khoảng trắng hợp lệ |
| `-Provider` | không | Mặc định `$env:SIGNING_PROVIDER`, nếu trống → `none` |
| `GITHUB_REF` | — | Provider khác `none` chỉ chạy khi ref khớp `tag_policy` cho phép; `selfsigned-test` bị từ chối trên tag |
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID` | theo provider | Không phải secret; token lấy từ OIDC (`azure/login`) |

| Mã thoát | Ý nghĩa |
|---|---|
| 0 | Đã ký + timestamp, hoặc tệp đã có chữ ký hợp lệ của ta (idempotent), hoặc provider `none` cho build nội bộ ngoài luồng phát hành |
| 1 | Lỗi chung / công cụ ký lỗi |
| 2 | Mọi TSA thất bại sau retry |
| 3 | Provider không được phép cho ref hiện tại |
| 4 | Thiếu biến cấu hình provider |
| 5 | Tệp có chữ ký vendor — từ chối ký lại (`VENDOR_RESIGNED`) |

Log: mỗi lần gọi thêm 1 dòng vào `dist/sign-log.jsonl`: `{ts, file, sha256_before, sha256_after, provider, tsa, attempts, result}` — không chứa token.

## 2. `verify.ps1`
```
pwsh -NoProfile -File tools/sign/verify.ps1 -Dist dist/ -Manifest packaging/bundle-manifest.json -Policy packaging/signing-policy.json `
     -Publisher "<bundle.publisher>" -MinisignPubKey <file|none> -Report dist/signing-report.json
```
- Duyệt: `*-setup.exe`, `*-offline-setup.exe`, mọi PE (`.exe`, `.dll`) sau khi giải nén payload (7-Zip) và portable zip.
- Với mỗi PE: `Get-AuthenticodeSignature` (Status), `signtool verify /pa /tw /v` (chuỗi + timestamp), digest, subject; so với `signers.ours`/`signers.vendor`.
- So sha256 từng binary giữa payload installer và portable (`PORTABLE_DIVERGES`).
- `-MinisignPubKey`: chạy `minisign -Vm <setup.exe> -x <setup.exe.sig> -P <pubkey>` (`SIG_ORDER` khi sai).
- Mã thoát: 0 nếu mọi kiểm tra đạt; 1 nếu có ≥ 1 lỗi (danh sách lỗi trong report, mã ổn định theo `signing-policy.json.error_codes`).
