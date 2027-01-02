# 06 — Môi trường & Bí mật
- **Mục đích**: Phân biệt dev/beta/prod, kiểm kê secret, xoay vòng.
- **Chủ sở hữu**: QA/Release Engineer. **Trạng thái**: Draft
- **Liên kết**: `01_CI_CD.md`, `03_AUTO_UPDATE.md`, `04_INFRA_TERRAFORM.md`

## 1. Môi trường
| Môi trường | Mục đích | Build | Hạ tầng | Updater | Sentry | Ký code |
|---|---|---|---|---|---|---|
| dev | Lập trình cục bộ/WSL | `tauri dev`, cross-compile | `envs/dev` hoặc mock cục bộ | tắt | project `-dev`/tắt | không |
| beta | Closed beta, nightly | tag `v*-beta.N` | `prod` stack, kênh `beta` | kênh beta | `literaw-desktop-prod` | có (cùng cert) |
| staging | Kiểm vận hành | artefact thử nghiệm | `envs/staging` | endpoint staging | `literaw-desktop-staging` | cert thử |
| prod | Phát hành | tag `v*.*.*` | `prod` | kênh stable | `literaw-desktop-prod` | có |
Cấu hình chọn bằng biến build `LITERAW_ENV` (dev|beta|prod) + file `config/<env>.toml` nhúng lúc compile; endpoint updater/Sentry/API không cho người dùng sửa trong bản prod.

## 2. Kiểm kê secret
| Secret | Nơi lưu | Ai truy cập | Chu kỳ xoay | Ảnh hưởng nếu lộ |
|---|---|---|---|---|
| Minisign private key (updater) | GH Env `production` + backup offline | Release Eng, Tech Lead | 12 tháng | Rất cao: phát tán update giả |
| Minisign passphrase | Trình quản lý mật khẩu (tách người) | 2 người | cùng key | như trên |
| Azure signing OIDC | Federated credential cho tag bảo vệ và GH Env `production` | CI ký | token ngắn hạn | Cao: ký mã độc |
| Cert EV/OV (nếu dùng) | Azure Key Vault HSM | Release Eng | theo hạn cert | Rất cao |
| Cloudflare API token (scoped) | GH Env | CI | 6 tháng | Cao |
| R2 access key (releases) | GH Env | CI publish | 6 tháng | Cao |
| R2 key (tfstate) | GH Env `infra-plan` (đọc); kho secret vận hành (ghi) | CI plan và người apply thủ công | 6 tháng | Trung bình |
| Sentry auth token | GH Env | CI | 6 tháng | Thấp–TB |
| Sentry DSN | Build-time env | CI | khi nghi lộ | Thấp (spam) |
| License ed25519 **private** | Máy offline/HSM; KHÔNG ở CI/Worker | 2 người | 24 tháng hoặc khi lộ | Rất cao: sinh key giả |
| License ed25519 public | Nhúng trong app | công khai | cùng cặp | — |


## 3. Quy tắc
1. Không commit secret; bật GitHub secret scanning + push protection; `gitleaks` trong PR.
2. Ký Azure qua OIDC federated credentials. Terraform apply và cấp secret Worker do người vận hành thực hiện ngoài CI.
3. Environment `production` bắt buộc reviewer; secret chỉ khả dụng trên tag.
4. PR từ fork không có secret.
5. Quyền tối thiểu: token Cloudflare chỉ trên account/bucket cần thiết.
6. Kiểm kê hằng quý; ghi vào sổ truy cập.

## 4. Quy trình xoay vòng
**Minisign (updater)**
1. Sinh cặp key mới. 2. Phát hành bản "cầu nối" ký bằng key cũ, nhúng pubkey mới (hỗ trợ kiểm cả hai trong 1 phiên bản chuyển tiếp). 3. Chờ ≥ 80% người dùng lên bản cầu nối. 4. Chuyển ký sang key mới. 5. Huỷ key cũ.
**Token Cloudflare/R2**: tạo token mới → cập nhật GH secret → chạy 1 pipeline thử → thu hồi token cũ.
**License signing key**: phát hành phiên bản app chấp nhận danh sách public key (key id `kid`); key cũ vẫn hợp lệ cho license đã bán; license mới ký key mới.
**Khi nghi lộ (khẩn cấp)**: thu hồi ngay, `blocked_versions` nếu cần, kiểm tra audit log, thông báo người dùng nếu ảnh hưởng, ghi postmortem.

## 5. Bàn giao & bus-factor
Tối thiểu 2 người có thể phát hành; hướng dẫn khôi phục key lưu ở nơi an toàn (không trong repo). **[Chính sách lưu trữ bí mật của công ty — TBD]**
