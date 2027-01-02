# TC-INT-INFRA-001 — root bootstrap hợp lệ; provider giả nên không cần token hay tài khoản.
mock_provider "cloudflare" {}

variables {
  account_id = "00000000000000000000000000000000"
}

run "bucket_state" {
  command = plan

  assert {
    condition     = cloudflare_r2_bucket.tfstate.name == "literaw-tfstate"
    error_message = "Bucket state phải tên literaw-tfstate (REQ-D05-01)."
  }

  assert {
    condition     = cloudflare_r2_bucket.tfstate.location == "apac"
    error_message = "Vị trí mặc định phải là apac (contracts/resources.md §1)."
  }
}
