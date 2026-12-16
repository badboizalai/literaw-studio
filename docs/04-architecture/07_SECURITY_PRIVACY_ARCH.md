# 07 — Security & Privacy Architecture

- **Mục đích:** Quy định bảo mật, quyền riêng tư, cấu hình Tauri, cập nhật có chữ ký, giấy phép offline, telemetry.
- **Phạm vi:** `literaw-app`, installer, dịch vụ phụ trợ.
- **Chủ sở hữu:** Tech Lead + QA/Release
- **Trạng thái:** Draft
- **Liên kết:** [ADR-009](adr/ADR-009-nsis-github-actions.md), [ADR-010](adr/ADR-010-license-model-ed25519.md), `11-legal`, `09-devops`

## 1. Threat model (tóm tắt STRIDE)
| Tài sản | Mối đe dọa | Biện pháp |
|---|---|---|
| Ảnh người dùng (riêng tư, ảnh cưới/khách hàng) | Rò rỉ qua mạng/telemetry | Offline-first; không bao giờ gửi ảnh/đường dẫn/EXIF; AI chạy cục bộ; CSP chặn mạng từ webview |
| File hệ thống | Webview bị XSS đọc/ghi tùy ý | Tauri capability tối thiểu, FS scope chỉ thư mục người dùng chọn, không `shell`/`http` plugin mở |
| Chuỗi cung ứng cập nhật | MITM đổi installer | Ký minisign/ed25519, kiểm trước khi cài, TLS, pin pubkey trong binary |
| Model AI | Model độc hại/hỏng | sha256 + chữ ký registry; ONNX chỉ nạp từ thư mục models; không `custom ops` từ ngoài |
| License | Crack/keygen | Chấp nhận rủi ro hợp lý (mua đứt, ed25519, ràng buộc nhẹ); không DRM ép buộc ảnh hưởng người dùng thật |
| Parser file (RAW/XMP/LUT/preset) | Fuzz → RCE/crash | LibRaw cập nhật; fuzz (`cargo-fuzz`) cho parser Rust; giới hạn kích thước; parse trong thread riêng + `catch_unwind` |
| Crash dump | PII | Scrub đường dẫn; opt-in |

## 2. Offline-first
- App khởi động, xử lý, export **không cần mạng**. Mọi kết nối là *tùy chọn* và qua một mô-đun duy nhất `literaw-app::net` (hỗ trợ proxy, timeout 10 s, không retry vô hạn).
- Danh sách miền được phép (hard-coded, đối chiếu CSP & capability): `updates.literaw.app`, `models.literaw.app`, `license.literaw.app`, `*.ingest.sentry.io` (nếu bật), `telemetry.literaw.app` (nếu bật). Không gọi font/CDN ngoài (bundle font cục bộ: Be Vietnam Pro / Inter, đủ dấu tiếng Việt).
- Chế độ "Air-gapped" trong Cài đặt: tắt toàn bộ mô-đun net.

## 3. Cấu hình Tauri v2
### 3.1 Capabilities (`src-tauri/capabilities/main.json`)
```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "main-capability",
  "description": "Quyền tối thiểu cho cửa sổ chính",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "core:window:allow-set-title",
    "core:window:allow-set-fullscreen",
    "core:event:default",
    "dialog:allow-open",
    "dialog:allow-save",
    "updater:default",
    "process:allow-restart",
    {"identifier": "fs:allow-read-file", "allow": [{"path": "$APPDATA/LiteRAW/**"}]},
    "clipboard-manager:allow-write-text"
  ]
}
```
- **Không bật**: `shell`, `http`, `fs:*` rộng, `opener` ngoài hộp thoại, `global-shortcut` (nếu không cần), `os` chi tiết.
- Mọi truy cập thư mục ảnh đi qua **commands Rust** (không qua plugin `fs` ở webview). Thư mục người dùng chọn qua `dialog` được thêm vào *runtime scope* (`app.fs_scope().allow_directory(path, recursive=true)`) và lưu trong settings (có nút thu hồi).
- Command **allowlist** theo `build.rs` (`tauri_build::Attributes::app_manifest(AppManifest::new().commands(&[...]))`), mỗi command gắn permission `allow-<name>`; không dùng wildcard.
### 3.2 CSP (`tauri.conf.json > app.security.csp`)
```
default-src 'self'; 
script-src 'self'; 
style-src 'self' 'unsafe-inline';           // Svelte scoped styles inject; xem xét nonce ở v1.1
img-src 'self' data: blob: literaw: http://literaw.localhost;
media-src 'self' blob:;
font-src 'self';
connect-src ipc: http://ipc.localhost literaw: http://literaw.localhost;   // KHÔNG https: ra ngoài từ webview
worker-src 'self' blob:;
object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'
```
Mạng ngoài chỉ phát sinh từ Rust (updater/model/license), không từ webview. `dangerousDisableAssetCspModification` = false. Không `eval`/`unsafe-eval`. Dùng `freezePrototype: true`.
### 3.3 Chống tấn công qua dữ liệu
- Guide Markdown render bằng `marked` + **DOMPurify**; link ngoài mở bằng nút xác nhận qua command `open_external(url)` có allowlist miền (docs của chúng ta).
- Sidecar/preset/xmp/cube parse ở Rust, validate bằng serde + giới hạn (số mask ≤ 64, points ≤ 100k, độ sâu JSON ≤ 32).
- Đường dẫn: canonicalize, từ chối symlink thoát scope, UNC cẩn trọng (`\\?\`).

## 4. Auto-update an toàn
- **Tauri updater** (`tauri-plugin-updater`): endpoint `https://updates.literaw.app/{{target}}/{{arch}}/{{current_version}}` trả JSON `{version, notes, pub_date, platforms:{windows-x86_64:{url, signature}}}`.
- **Chữ ký:** khóa **minisign/ed25519** do `tauri signer generate`; **khóa riêng chỉ nằm ở GitHub Actions secret** (`TAURI_SIGNING_PRIVATE_KEY`, + password), không bao giờ trong repo; **public key** nhúng trong `tauri.conf.json > plugins.updater.pubkey`. Updater tự xác minh chữ ký trước khi chạy installer; thất bại → hủy, báo lỗi `E_UPDATE_SIGNATURE`.
- `installMode: "passive"` (NSIS), nâng cấp giữ settings. Kênh `stable`/`beta` (endpoint khác). Phiên bản chỉ được **tiến lên** (chống downgrade attack: so sánh semver trước khi cài).
- Phát hành: artefact + `.sig` → R2; manifest tạo bởi Worker từ release GitHub (09-devops). Xoay khóa: hỗ trợ 2 pubkey (hiện tại + dự phòng) bằng bản cập nhật cầu nối.
- **Code signing Authenticode** (EV/OV) cho `.exe` để tránh SmartScreen: chuỗi build trên windows-latest với cert trong Azure Key Vault/HSM (signtool/AzureSignTool); chưa có cert → tài liệu hóa cảnh báo SmartScreen ở sổ hướng dẫn.

## 5. License key crypto (offline ed25519)
Chi tiết quyết định: ADR-010.
```mermaid
sequenceDiagram
  participant U as Người dùng
  participant S as License service (offline signer / Worker)
  participant A as App
  U->>S: Mua (email, order_id)
  S->>S: payload = {lid, email_hash, edition, issued, features, max_major}
  S->>S: sig = Ed25519_sign(sk, canonical(payload))
  S-->>U: license.lic = base64url(payload) "." base64url(sig)  (hoặc chuỗi key dạng LRAW-XXXX…)
  U->>A: Nhập/nạp file license.lic
  A->>A: verify(pk_embedded, payload, sig)  (offline)
  A->>A: so sánh edition/max_major với phiên bản app -> mở khóa
```
- **Payload** (JSON canonical): `{"v":1,"lid":"uuid","name":"Nguyen Van A","email_sha256":"…","edition":"standard","features":["core","ai_retouch"],"issued":"2026-03-01","max_major":1,"seats":1}`; `max_major`: mua đứt cập nhật trong major 1.x.
- **Khóa:** `sk` ở HSM/offline (YubiKey/KMS); `pk` nhúng trong binary (`const PUBKEY: [u8;32]`) + bản dự phòng; thư viện `ed25519-dalek`; so sánh hằng thời gian.
- **Ràng buộc máy (mềm, tùy chọn):** hash(`MachineGuid` + CPU id) lưu *cục bộ* khi kích hoạt online (`seats` = 2 máy) — **không** bắt buộc cho chế độ offline; nếu offline hoàn toàn, tin cậy theo `seats` khai báo + khuyến nghị.
- **Thu hồi:** danh sách thu hồi (CRL) ký, tải tùy chọn mỗi 30 ngày khi online; hết hạn → vẫn dùng (grace vô thời hạn cho bản đã mua) nhưng không nhận cập nhật mới.
- **Chống sửa nhẹ:** kiểm chữ ký tại nhiều điểm; không có "kill switch" từ xa làm mất ảnh của người dùng — **nguyên tắc: không bao giờ khóa quyền truy cập dữ liệu/xuất ảnh đã chỉnh**. Chế độ chưa kích hoạt = Trial 14–30 ngày hoặc watermark nhẹ khi xuất (quyết định sản phẩm — 02-ba).
- Lưu license: `%APPDATA%/LiteRAW/license.lic` (không mã hóa, không bí mật — chỉ chữ ký).

## 6. Telemetry & crash (opt-in, tối thiểu dữ liệu)
| Mục | Mặc định | Dữ liệu |
|---|---|---|
| Crash report (Sentry) | **Tắt**, hỏi lần crash đầu tiên (hộp thoại rõ ràng, có xem trước nội dung) | version, OS build, GPU/driver, stack trace đã scrub, 50 dòng log đã scrub; **không** tên file/đường dẫn (thay `%USERPROFILE%`→`~`, hash tên file), không ảnh/thumbnail |
| Telemetry sử dụng (PostHog self-host) | **Tắt** | sự kiện ẩn danh: tên tính năng được dùng (`feature=retouch.skin_smooth`), thời gian xử lý (bucket), cấu hình máy (GPU vendor, RAM bucket), ngôn ngữ; ID ngẫu nhiên (UUIDv4, đặt lại được); **không** IP lưu (cắt tại proxy), không email |
| Update check | Bật (có thể tắt) | version hiện tại, target/arch, channel; không ID |
- Cơ chế: consent dialog khi cài/chạy lần đầu (mặc định "Không"), lưu `privacy.consent_version`; đổi bất cứ lúc nào; "Xem dữ liệu sẽ gửi" (log cục bộ `telemetry-outbox.jsonl` hiển thị trong UI).
- Lưu giữ: 90 ngày; xóa theo yêu cầu bằng ID. Tuân thủ **Nghị định 13/2023/NĐ-CP** (bảo vệ dữ liệu cá nhân VN) & GDPR (nếu bán EU): chính sách riêng tư song ngữ, đồng ý rõ ràng.
- **Không** gửi dữ liệu liên quan khuôn mặt (landmark, mask, embedding) ra ngoài trong mọi trường hợp. Face landmark/parsing xử lý cục bộ; ghi chú này đưa vào chính sách quyền riêng tư.

## 7. Bảo mật build & phân phối
- Dependency: `cargo audit` + `cargo deny` (license & advisory), `pnpm audit` / `osv-scanner`; Dependabot; SBOM (CycloneDX) đính vào release.
- CI secrets chỉ ở environment `release` có required reviewer; runner windows-latest; artefact checksum SHA-256 công bố.
- Reproducibility: `Cargo.lock`, `pnpm-lock.yaml`, `--locked`; pin phiên bản LibRaw (git tag) & onnxruntime (sha256).
- Third-party notices tự sinh (`cargo-about`, `license-checker`) bundled trong About.
- Checklist trước release: xem `08-qa` (security checklist: CSP test, fuzz 1h, signature tamper test, license tamper test).
