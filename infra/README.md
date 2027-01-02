# Hạ tầng LiteRAW (SPEC-D05)

Hạ tầng chỉ phục vụ dịch vụ tùy chọn; ứng dụng chạy không cần nó.

Phiên bản Terraform ghim ở `.terraform-version` (`required_version = "~> 1.10"`).

## Kiểm tra cục bộ (không cần tài khoản hay token)

Chạy từ gốc repo:

```bash
terraform fmt -check -recursive infra
terraform -chdir=infra/envs/bootstrap init -backend=false
terraform -chdir=infra/envs/bootstrap validate
terraform -chdir=infra/envs/bootstrap test      # provider giả
tflint --chdir=infra/envs/bootstrap --config="$PWD/infra/.tflint.hcl"
trivy config --severity HIGH,CRITICAL --exit-code 1 infra
```

Lần `init` đầu tiên tạo `envs/bootstrap/.terraform.lock.hcl`. Phải commit tệp này với hash cho cả hai nền tảng (REQ-D05-02):

```bash
terraform -chdir=infra/envs/bootstrap providers lock -platform=linux_amd64 -platform=windows_amd64
```

## Bootstrap thật (người vận hành, chạy một lần, ngoài CI)

**Chỉ làm sau khi đóng các cổng ở spec §10** (gồm Q-D05-02 pháp lý và BLK-003 tài khoản). Agent và CI không chạy bước này.

1. Đặt `CLOUDFLARE_API_TOKEN` (token apply) trong biến môi trường, không ghi vào tệp.
2. Trong `infra/envs/bootstrap`: `terraform init`, rồi `terraform plan -var account_id=<id> -out=bootstrap.tfplan`.
3. Người khác duyệt plan; người vận hành tự áp dụng đúng tệp plan đó.

State của root này nằm cục bộ (`terraform.tfstate`), **không commit**; lưu một bản sao ở nơi an toàn của đội vận hành.

## Bucket `literaw-tfstate`

- Không bật public `r2.dev`, không gắn custom domain.
- Quyền (REQ-D05-15): chỉ token plan được đọc, chỉ tài khoản vận hành apply được ghi.
- R2 không có object versioning kiểu S3, nên dùng sao lưu: trước mỗi lần apply, chép `<env>/terraform.tfstate` sang nơi an toàn của đội vận hành (ví dụ `aws s3 cp --endpoint-url https://<account_id>.r2.cloudflarestorage.com`).
- `prevent_destroy = true`: Terraform từ chối xóa bucket này.
