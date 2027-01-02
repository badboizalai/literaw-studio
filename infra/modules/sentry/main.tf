# Module Sentry (REQ-D05-09). Provider (token, endpoint theo vùng) do root cấu hình.
# Scrub phía server chưa khai bằng Terraform: theo checklist ở infra/RUNBOOK.md trước khi bật DSN.
# Hai alert rule chưa có: cần đối chiếu schema provider (xem infra/RUNBOOK.md).
terraform {
  required_version = "~> 1.10"

  required_providers {
    sentry = {
      source  = "jianyuan/sentry"
      version = "~> 0.14"
    }
  }
}

resource "sentry_project" "desktop" {
  organization = var.sentry_org
  teams        = var.teams
  name         = "literaw-desktop-${var.env}"
  slug         = "literaw-desktop-${var.env}"
  platform     = "native"
}

resource "sentry_key" "desktop" {
  organization = var.sentry_org
  project      = sentry_project.desktop.slug
  name         = "desktop-dsn"
}
