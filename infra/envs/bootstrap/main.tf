# Bootstrap: chỉ tạo bucket chứa state của các root khác; state của root này nằm cục bộ (REQ-D05-01).
terraform {
  required_version = "~> 1.10"

  required_providers {
    cloudflare = {
      source  = "cloudflare/cloudflare"
      version = "~> 5.30.0"
    }
  }
}

# Token lấy từ biến môi trường CLOUDFLARE_API_TOKEN, không nằm trong mã hay tfvars.
provider "cloudflare" {}

resource "cloudflare_r2_bucket" "tfstate" {
  account_id = var.account_id
  name       = "literaw-tfstate"
  location   = var.r2_location

  lifecycle {
    prevent_destroy = true
  }
}
