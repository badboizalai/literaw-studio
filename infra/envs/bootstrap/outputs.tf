output "tfstate_bucket" {
  value       = cloudflare_r2_bucket.tfstate.name
  description = "Tên bucket cho S3 backend của dev, staging, prod."
}
