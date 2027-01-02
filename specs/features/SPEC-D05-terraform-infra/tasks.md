---
id: TASKS-D05
spec: SPEC-D05
status: Active
---
# Tasks — SPEC-D05

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** `terraform fmt -check`, `validate` 4 root, `tflint`, `trivy config` xanh; `plan_assert.py` xanh với plan staging (khi có token); không secret trong mã/state/plan; chỉ sửa file trong `Files`; RTM + `verification.md` cập nhật; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 04, 05, 06}`; `{03, 04, 05, 06} → 07 → 08 → 09`; `08 → 10`; `{09, 10} → 11`. IMP liên quan: IMP-FND-010, IMP-UPD-002.

## T-D05-01 — Bootstrap: `.terraform-version`, `envs/bootstrap`, `.tflint.hcl`, README
- **Việc người:** QA/Release Engineer thiết lập bucket/account thật sau cổng §10.
- **Refs:** REQ-D05-01, REQ-D05-02, REQ-D05-15, AC-D05-01
- **Depends:** SPEC-F00 T-F00-02
- **Files:** `infra/.terraform-version`, `infra/.tflint.hcl`, `infra/envs/bootstrap/**`, `infra/README.md`
- **Mô tả:** Bucket `literaw-tfstate` (versioning/sao lưu), state cục bộ cho bootstrap (không commit `*.tfstate`), `.gitignore` cho `.terraform/`.
- **Routing:** model=haiku · effort=low · agent=implementer-rust (HCL)
- **Test trước:** TC-INT-INFRA-001 (validate root bootstrap)
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** In progress (HCL đã viết; chưa chạy terraform/tflint/trivy, thiếu `.terraform.lock.hcl` — xem verification.md)

## T-D05-02 — Spike provider Cloudflare v5 (timebox 0,5 ngày, không merge)
- **Refs:** REQ-D05-05, REQ-D05-07, plan §6
- **Depends:** T-D05-01
- **Files:** nhánh `spike/d05-cf-v5` (ghi chú kết quả vào PR mô tả + `infra/README.md` ở T-D05-03)
- **Mô tả:** Xác minh tên resource/attribute cho R2 custom domain, lifecycle, cache rule, rate limit, D1, workers_script bindings, cron; liệt kê chỗ cần `wrangler` thay Terraform.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **DoD:** Bảng "resource → hỗ trợ/không" trong PR; không merge.
- **Trạng thái:** Todo

## T-D05-03 — Module `cf_r2` + `cf_dns_cdn` (bucket, domain, cache, lifecycle, rate limit, notification)
- **Refs:** REQ-D05-03, REQ-D05-04, REQ-D05-05, REQ-D05-07, REQ-D05-17, AC-D05-02, AC-D05-03, AC-D05-04, `contracts/resources.md`
- **Depends:** T-D05-02
- **Files:** `infra/modules/cf_r2/**`, `infra/modules/cf_dns_cdn/**`
- **Mô tả:** Biến `domain` + hostname mặc định; `prevent_destroy` cho prod (biến `protect`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (HCL)
- **Test trước:** TC-INT-INFRA-002, TC-INT-INFRA-003 (assert tương ứng trong `plan_assert.py`)
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D05-04 — Module `cf_d1_kv` + `cf_worker` (script, route, binding, cron)
- **Refs:** REQ-D05-06, REQ-D05-08, AC-D05-04, AC-D05-05
- **Depends:** T-D05-02, SPEC-D04 T-D04-08
- **Files:** `infra/modules/cf_d1_kv/**`, `infra/modules/cf_worker/**`
- **Mô tả:** Artefact `workers/*/dist/index.js`; binding theo `contracts/resources.md`; cron backup cho `license`; logs tắt ở staging/prod.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (HCL)
- **Test trước:** TC-INT-INFRA-003, TC-INT-INFRA-004
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D05-05 — Module `sentry` (project, key, alert, scrub)
- **Việc người:** QA/Release Engineer dùng tài khoản Sentry để cấu hình thủ công nếu provider thiếu cờ và xác nhận checklist.
- **Refs:** REQ-D05-09, AC-D05-06
- **Depends:** T-D05-01
- **Files:** `infra/modules/sentry/**`, `infra/RUNBOOK.md` (checklist scrub)
- **Mô tả:** Provider ghim; vùng từ biến `sentry_region`, mặc định EU; output DSN `sensitive`. Nếu provider thiếu cờ scrub, QA cấu hình và ghi checklist RUNBOOK trước khi bật DSN.
- **Routing:** model=haiku · effort=low · agent=implementer-rust (HCL)
- **Test trước:** TC-INT-INFRA-006
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** In progress (có project, key, DSN sensitive, checklist RUNBOOK; thiếu 2 alert rule; chưa chạy terraform/tflint/trivy — xem verification.md)

## T-D05-06 — `plan_assert.py` + fixture plan JSON
- **Refs:** REQ-D05-04…REQ-D05-09, REQ-D05-12, REQ-D05-15, AC-D05-03, AC-D05-04, AC-D05-08
- **Depends:** T-D05-01
- **Files:** `infra/tests/plan_assert.py`, `infra/tests/fixtures/*.json`, `infra/tests/test_plan_assert.py`
- **Mô tả:** Đọc `terraform show -json`; assert bảng `contracts/resources.md`; phát hiện destroy/replace prod; quét attribute giống secret. Chạy với `python3 -I`.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** fixture đạt/không đạt cho từng rule
- **DoD:** DoD chung (đầu tệp) + pytest xanh.
- **Trạng thái:** Done (PR #812)

## T-D05-07 — Roots `envs/{dev,staging,prod}` + tfvars
- **Refs:** REQ-D05-01, REQ-D05-03, REQ-D05-12, AC-D05-01, AC-D05-02, AC-D05-08
- **Depends:** T-D05-03, T-D05-04, T-D05-05, T-D05-06
- **Files:** `infra/envs/{dev,staging,prod}/**`
- **Mô tả:** Backend S3 R2 `use_lockfile`; `protect = true` ở prod; `enable_telemetry = false` mặc định.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust (HCL)
- **Test trước:** TC-INT-INFRA-001, TC-INT-INFRA-008
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D05-08 — Workflow `infra.yml` (static và plan)
- **Việc người:** QA/Release Engineer đặt token chỉ đọc và bật required check.
- **Refs:** REQ-D05-10, REQ-D05-11, REQ-D05-13, REQ-D05-15, REQ-D05-16, AC-D05-07, AC-D05-08, `contracts/infra.workflow.yml`
- **Depends:** T-D05-07, SPEC-F00 T-F00-14
- **Files:** `.github/workflows/infra.yml`
- **Mô tả:** Theo phác thảo: fmt, validate, tflint, trivy và plan; PR từ fork chỉ static. Token environment `infra-plan` chỉ đọc. Apply và cấp secret do người vận hành thực hiện ở T-D05-09 và T-D05-11.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-INFRA-007 (PR canary lỗi fmt), TC-INT-INFRA-011
- **DoD:** DoD chung (đầu tệp) + bật required check cho path `infra/**`.
- **Trạng thái:** Todo

## T-D05-09 — Apply staging + diễn tập backup/restore + notification
- **Refs:** REQ-D05-08, REQ-D05-13, REQ-D05-17, AC-D05-05, AC-D05-09, AC-D05-12
- **Depends:** T-D05-08
- **Files:** `infra/RUNBOOK.md` (ghi kết quả diễn tập), `specs/features/SPEC-D05-terraform-infra/verification.md`
- **Mô tả:** Sau khi đóng cổng §10, apply staging thủ công ngoài CI với hash plan đã duyệt; đặt secret qua `wrangler secret put`; chạy cron backup; restore vào D1 trống; giả lập 5xx; đo thời gian.
- **Routing:** model=human · effort=medium · agent=QA/Release (Sonnet hỗ trợ viết runbook)
- **Test trước:** TC-INT-INFRA-005, TC-INT-INFRA-009, TC-INT-INFRA-012
- **DoD:** DoD chung (đầu tệp) + số đo RTO trong verification.
- **Trạng thái:** Todo

## T-D05-10 — Drift job hằng tuần trong `nightly.yml`
- **Việc người:** QA/Release Engineer cấp token chỉ đọc và xác nhận drift trên môi trường thử.
- **Refs:** REQ-D05-14, AC-D05-10
- **Depends:** T-D05-08
- **Files:** `.github/workflows/nightly.yml` (job `infra-drift`)
- **Mô tả:** `plan -detailed-exitcode` prod bằng token đọc; exit 2 → tạo/cập nhật issue `infra-drift` qua `gh`.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-INFRA-010
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D05-11 — RUNBOOK hoàn chỉnh + verification + RTM
- **Việc người:** QA/Release Engineer kiểm checklist, xử lý secret, chạy apply prod thủ công và đối soát chi phí.
- **Refs:** REQ-D05-18, mọi AC-D05-*
- **Depends:** T-D05-09, T-D05-10
- **Files:** `infra/RUNBOOK.md`, `specs/features/SPEC-D05-terraform-infra/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Runbook có lệnh và RTO (REQ-D05-18), checklist Sentry, kiểm plan/secret và thủ tục người vận hành tự apply prod sau staging khi đóng cổng §10; tổng hợp verification và đo chi phí tháng đầu.
- **Routing:** model=sonnet · effort=low
- **Test trước:** TC-PERF-INFRA-001, TC-PERF-INFRA-002
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian
