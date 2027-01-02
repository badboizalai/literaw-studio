variable "account_id" {
  type        = string
  description = "ID tài khoản Cloudflare."
}

variable "r2_location" {
  type        = string
  default     = "apac"
  description = "Vị trí bucket R2 (Q-21)."
}
