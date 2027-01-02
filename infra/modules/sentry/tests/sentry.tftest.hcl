# TC-INT-INFRA-006 — project, DSN key, output sensitive; provider giả nên không cần token.
mock_provider "sentry" {}

variables {
  env        = "staging"
  sentry_org = "org-example"
  teams      = ["team-example"]
}

run "project_and_key" {
  command = plan

  assert {
    condition     = sentry_project.desktop.name == "literaw-desktop-staging" && sentry_project.desktop.platform == "native"
    error_message = "Project phải tên literaw-desktop-<env>, platform native (REQ-D05-09)."
  }

  assert {
    condition     = sentry_project.desktop.default_key == false && sentry_project.desktop.default_rules == false
    error_message = "Project không tự tạo DSN key hoặc alert mặc định."
  }

  assert {
    condition     = sentry_key.desktop.name == "desktop-dsn"
    error_message = "DSN key phải tên desktop-dsn (contracts/resources.md §5)."
  }

  assert {
    condition     = issensitive(output.sentry_dsn)
    error_message = "DSN chỉ được xuất qua output sensitive (REQ-D05-09)."
  }

  assert {
    condition     = output.sentry_region == "eu"
    error_message = "Vùng mặc định phải là eu."
  }
}

run "bad_region" {
  command = plan

  variables {
    sentry_region = "apac"
  }

  expect_failures = [var.sentry_region]
}
