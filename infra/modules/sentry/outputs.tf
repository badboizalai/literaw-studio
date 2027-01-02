output "sentry_dsn" {
  value     = sentry_key.desktop.dsn["public"]
  sensitive = true
}

output "sentry_region" {
  value = var.sentry_region
}
