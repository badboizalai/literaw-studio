# 04 — Hạ tầng tùy chọn (Terraform)
- **Mục đích**: IaC cho dịch vụ phụ trợ: phân phối bản cài/model, update manifest, license activation, crash report.
- **Phạm vi**: App desktop không cần server để chạy (offline-first). Hạ tầng này là tùy chọn.
- **Chủ sở hữu**: QA/Release Engineer + Tech Lead. **Trạng thái**: Draft
- **Liên kết**: `03_AUTO_UPDATE.md`, `05_OBSERVABILITY.md`, `06_ENVIRONMENTS_SECRETS.md`, `../10-release-ops/03_LICENSING_DISTRIBUTION.md`

## 1. Thành phần
Hostname dưới `var.domain` (mặc định `dl`, `models`, `updates`, `api`, `t`; ví dụ `.literaw.example`) (DEC-141).
| Thành phần | Dịch vụ | Mục đích |
|---|---|---|
| `dl.<domain>` | R2 bucket `literaw-releases` + custom domain | Installer, portable, `.sig` |
| `models.<domain>` | R2 bucket `literaw-models` | Model AI (tải lazy, SHA256) |
| `updates.<domain>` | Worker | Update manifest + rollout |
| `api.<domain>` | Worker + D1 (+KV cache) | Kích hoạt license, đếm máy |
| Crash | Sentry (SaaS) | Báo lỗi/minidump |
| Telemetry | PostHog (tuỳ chọn) | Sự kiện opt-in |

## 2. Cấu trúc thư mục
```
infra/
  modules/
    cf_r2/          # bucket + custom domain + CORS + lifecycle
    cf_worker/      # worker script, routes, bindings
    cf_d1_kv/       # D1 license DB, KV config
    sentry/         # project, key, alert rules
    posthog/        # (tuỳ chọn) project qua provider hoặc self-host
  envs/            # root bootstrap, dev, staging, prod (DEC-142); beta là kênh trong stack prod
    bootstrap/ main.tf   # state cục bộ
    dev/   main.tf backend.tf terraform.tfvars
    staging/ main.tf backend.tf terraform.tfvars
    prod/  main.tf backend.tf terraform.tfvars
  workers/
    update/ license/   # mã TypeScript, build bằng wrangler
```

## 3. State backend
State lưu trong chính R2 (S3-compatible), khóa bằng `use_lockfile` (Terraform `~> 1.10`, DEC-143).
```hcl
# envs/prod/backend.tf
terraform {
  required_version = "~> 1.10"  # DEC-143
  backend "s3" {
    bucket                      = "literaw-tfstate"
    key                         = "prod/terraform.tfstate"
    region                      = "auto"
    skip_credentials_validation = true
    skip_region_validation      = true
    skip_requesting_account_id  = true
    skip_metadata_api_check     = true
    skip_s3_checksum            = true
    use_path_style              = true
    use_lockfile                = true
    endpoints = { s3 = "https://<ACCOUNT_ID>.r2.cloudflarestorage.com" }
  }
  required_providers {
    cloudflare = { source = "cloudflare/cloudflare", version = "~> 5.0" }
    sentry     = { source = "jianyuan/sentry",       version = "~> 0.14" }
  }
}
```
CI (`infra.yml`, DEC-143) chỉ chạy fmt, validate, tflint, trivy và plan bằng token chỉ đọc (bao gồm plan kiểm drift hằng tuần). Terraform dùng nội bộ; QA/Release Engineer luôn tự chạy apply ngoài CI với hash plan được người khác duyệt, sau khi đóng các cổng SPEC-D05 §10.

(Phiên bản provider và tên resource Cloudflare v5 thay đổi nhanh — **cần xác minh với tài liệu hiện hành khi triển khai**.)

## 4. Module R2
```hcl
# modules/cf_r2/main.tf
variable "account_id" { type = string }
variable "bucket"     { type = string }
variable "domain"     { type = string }
variable "zone_id"    { type = string }

resource "cloudflare_r2_bucket" "this" {
  account_id = var.account_id
  name       = var.bucket
  location   = "apac"
}

resource "cloudflare_r2_custom_domain" "this" {
  account_id  = var.account_id
  bucket_name = cloudflare_r2_bucket.this.name
  domain      = var.domain
  zone_id     = var.zone_id
  enabled     = true
  min_tls     = "1.2"
}
```
Lifecycle: bản `beta` nightly xoá sau 30 ngày; bản stable giữ vô thời hạn (cấu hình qua `cloudflare_r2_bucket_lifecycle`).

## 5. Module Worker + D1 + KV
```hcl
# modules/cf_d1_kv/main.tf
resource "cloudflare_d1_database" "licenses" {
  account_id = var.account_id
  name       = "literaw-licenses-${var.env}"
}
resource "cloudflare_workers_kv_namespace" "config" {
  account_id = var.account_id
  title      = "literaw-config-${var.env}"
}

# modules/cf_worker/main.tf
resource "cloudflare_workers_script" "update" {
  account_id  = var.account_id
  script_name = "literaw-update-${var.env}"
  content     = file("${path.module}/../../workers/update/dist/index.js")
  main_module = "index.js"
  bindings = [
    { type = "r2_bucket", name = "RELEASES", bucket_name = var.releases_bucket },
    { type = "kv_namespace", name = "CONFIG", namespace_id = var.kv_id },
  ]
}
resource "cloudflare_workers_route" "update" {
  zone_id = var.zone_id
  pattern = "updates.${var.domain}/*"
  script  = cloudflare_workers_script.update.script_name
}
```
QA/Release Engineer dùng `wrangler secret put` ngoài CI để đặt khóa kích hoạt riêng và token support. Terraform và state không chứa các giá trị này. Worker xác minh license qua public key phát hành theo DEC-139.

D1 dùng [schema Worker của SPEC-D04](../../specs/features/SPEC-D04-license-trial-activation/contracts/worker-d1.sql) với `lid`, thông tin slot và `machine_hash`. Sổ cấp phát có liên kết email↔`lid` ở offline theo DEC-136.

Theo [OpenAPI của SPEC-D04](../../specs/features/SPEC-D04-license-trial-activation/contracts/activation-api.openapi.yaml), `POST /v1/activate` nhận `{license, machine_hash, app_version}` và trả token ký gắn máy. Các route còn lại là `POST /v1/deactivate`, `POST /v1/activate-offline` và `GET /v1/crl`. Chủ trì và điều kiện triển khai dữ liệu thật nằm ở cổng trước phát hành của SPEC-D04/D05.

## 6. Sentry
```hcl
provider "sentry" { token = var.sentry_token }

resource "sentry_project" "desktop" {
  organization = var.sentry_org
  teams        = ["engineering"]
  name         = "literaw-desktop-${var.env}"
  slug         = "literaw-desktop-${var.env}"
  platform     = "native"
}
resource "sentry_key" "default" {
  organization = var.sentry_org
  project      = sentry_project.desktop.slug
  name         = "desktop-dsn"
}
output "dsn" { value = sentry_key.default.dsn_public, sensitive = true }
```
Vùng Sentry là biến `sentry_region`, mặc định EU. Nếu provider thiếu cờ scrub IP hoặc data scrubber, QA/Release Engineer đặt thủ công và ghi checklist trước khi bật DSN. Cổng pháp lý và tài khoản nằm ở SPEC-D05 §10.

Alert rule (issue mới ở release mới, crash-free < 99%) cấu hình bằng `sentry_issue_alert` / `sentry_metric_alert`. DSN không phải bí mật tuyệt đối nhưng không commit; truyền qua CI.

## 7. PostHog (tuỳ chọn)
Mặc định dùng PostHog Cloud EU hoặc tự host (Docker) trên VPS nhỏ; Terraform chỉ cấu hình DNS `t.<domain>` tới proxy để tránh adblock và quản lý chủ quyền dữ liệu. **Cần xác minh** với luật VN về chuyển dữ liệu ra nước ngoài (Luật 91/2025/QH15 + NĐ 356/2025, DEC-026) nếu telemetry chứa định danh — thiết kế hiện tại chỉ có sự kiện ẩn danh.

## 8. Biến & bí mật
- Môi trường = root riêng `bootstrap`, `dev`, `staging`, `prod`; kênh beta nằm trong stack `prod` (DEC-142). Hostname = `var.domain` + `dl`/`models`/`updates`/`api`/`t` (DEC-141).
- `TF_VAR_cloudflare_api_token`, `TF_VAR_sentry_token`, `AWS_ACCESS_KEY_ID/SECRET` (R2 state) từ GitHub Environment; CI chỉ giữ thông tin xác thực đọc trong `infra-plan`; quyền ghi cấp riêng cho người vận hành để apply ngoài CI theo §3.
- State chứa giá trị nhạy cảm → bucket state riêng, không public, bật versioning.

## 9. Ước tính chi phí (hàng tháng, giả định 5.000 người dùng, 1 lần cập nhật/tháng)
| Mục | Ước tính |
|---|---|
| R2 lưu trữ ~20 GB (installer, model) | ~0,3 USD (10 GB đầu miễn phí) |
| R2 egress | 0 (không tính phí) |
| R2 Class B ops ~ 1 triệu | ~0,4 USD |
| Workers (free 100k req/ngày; Paid 5 USD) | 0–5 USD |
| D1/KV | trong free/Paid |
| Sentry Team | ~26 USD (hoặc free tier giai đoạn beta) |
| PostHog | free tier tới 1M sự kiện |
| Tên miền `.vn` | ~ 0,8–1 triệu VNĐ/năm |
| **Tổng** | **~ 5–35 USD/tháng** (giá chỉ mang tính ước tính, **cần kiểm tra bảng giá hiện hành**) |

## 10. Runbook
| Sự cố | Hành động |
|---|---|
| Manifest sai/bản lỗi đang phát tán | Chỉnh `rollout_percent=0` / `blocked_versions` trong KV, xác nhận sau 5 phút |
| Worker lỗi 5xx | `wrangler rollback`; client mặc định im lặng khi lỗi mạng, app không bị ảnh hưởng |
| R2 domain hết hạn cert | Kiểm tra trạng thái custom domain; fallback link GitHub Releases |
| Lộ token Cloudflare | Revoke, xoay vòng, `terraform plan` kiểm tra drift (workflow drift của `infra.yml`, DEC-143), xem audit log |
| License API sập | App dùng token đã lưu cục bộ (offline); không khoá người dùng |
| Khôi phục | QA/Release Engineer tự chạy `terraform apply` ngoài CI theo từng root môi trường (DEC-142) + restore D1 export hằng tuần (cron export ra R2) |

## 11. Phương án AWS (tóm tắt)
| Cloudflare | AWS tương đương |
|---|---|
| R2 | S3 + CloudFront (OAC) |
| Worker (manifest, license) | Lambda (Function URL) + API Gateway HTTP API |
| D1/KV | DynamoDB (on-demand) |
| Custom domain | Route 53 + ACM |
Module tương ứng: `modules/aws_s3_cf`, `modules/aws_lambda_api`. Khác biệt: có phí egress CloudFront (~0,085 USD/GB đầu, **kiểm tra lại**), cần region ap-southeast-1 cho độ trễ VN. Chỉ chọn AWS nếu yêu cầu pháp lý/doanh nghiệp bắt buộc; mặc định là Cloudflare vì rẻ và đơn giản.
