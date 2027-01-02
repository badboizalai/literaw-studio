variable "env" {
  type = string

  validation {
    condition     = contains(["dev", "staging", "prod"], var.env)
    error_message = "env phải là dev, staging hoặc prod."
  }
}

variable "sentry_org" {
  type        = string
  description = "Slug của organization Sentry đã tạo sẵn."
}

variable "teams" {
  type        = list(string)
  description = "Slug các team sở hữu project."
}

variable "sentry_region" {
  type        = string
  default     = "eu"
  description = "Vùng lưu dữ liệu; chọn khi tạo organization. Cổng pháp lý ở spec §10."

  validation {
    condition     = contains(["eu", "us"], var.sentry_region)
    error_message = "sentry_region phải là eu hoặc us."
  }
}
