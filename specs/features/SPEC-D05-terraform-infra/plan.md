---
id: PLAN-D05
spec: SPEC-D05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-D05

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Hạ tầng chỉ phục vụ dịch vụ tùy chọn; sập không chặn app (REQ-D05-17, TC của D03/D04) |
| 1.2–1.4 Riêng tư | Đạt có điều kiện | Logs Worker license tắt, Sentry scrub IP; vùng dữ liệu chờ Q-21 |
| 8 License | Cần Legal | Terraform BUSL-1.1 chỉ dùng nội bộ CI (Q-D05-02); tflint MPL-2.0, trivy Apache-2.0 không phân phối |
| 10 Test-first | Đạt | Assert plan JSON viết cùng module; static check chặn merge |
| 12.3 Ký số / bí mật | Đạt | Không secret trong state/plan; token tách 3 phạm vi; khóa riêng không bao giờ ở hạ tầng |
| 13 Quy trình | Đạt | `apply` thủ công, reviewer ≠ người kích hoạt |

## 2. Thiết kế
### 2.1 Cấu trúc
```
infra/
  .terraform-version            # 1.10.x
  .tflint.hcl
  modules/
    cf_r2/          # bucket, custom domain, lifecycle, (không r2.dev)
    cf_dns_cdn/     # cache rules, rate limit rule, notifications
    cf_d1_kv/       # D1 + migration (null_resource gọi wrangler d1 migrations apply) + KV
    cf_worker/      # workers_script (artefact dist), routes, bindings, cron trigger
    sentry/         # project, key, alert rules
    posthog_proxy/  # DNS t.<domain> → proxy (count = var.enable_telemetry ? 1 : 0) — chờ D06/Q-21
  envs/
    bootstrap/      # bucket literaw-tfstate (state cục bộ, chạy 1 lần, hướng dẫn trong RUNBOOK)
    dev/ staging/ prod/   # main.tf backend.tf <env>.tfvars (không secret)
  tests/plan_assert.py    # đọc terraform show -json, assert theo contracts/resources.md
  README.md RUNBOOK.md
workers/{update,license}/dist/index.js   # artefact do D03/D04 build (pnpm build) trước plan
```
### 2.2 Luồng CI
```mermaid
flowchart LR
  PR["PR sửa infra/** hoặc workers/**"] --> S["infra-static (không secret):\nfmt -check, init -backend=false, validate x4,\ntflint, trivy config, build workers"]
  S --> F{PR từ fork?}
  F -- có --> E[kết thúc: chỉ static]
  F -- không --> P["infra-plan (env infra-plan, token đọc):\nplan staging + prod -lock=false,\nshow -json → plan_assert.py,\nchặn destroy/replace prod,\ngitleaks trên plan.txt"]
  P --> A["artefact plan.txt + summary"]
  M["merge main"] --> D["workflow_dispatch apply\n(env infra, reviewer ≠ actor)"]
  D --> ST[apply staging] --> PRD[apply prod: plan lại, so hash] --> SEC["job secrets: wrangler secret put\n(từ GH Env, không qua TF)"]
  N["nightly.yml (CN)"] --> DR["plan -detailed-exitcode prod → issue infra-drift"]
```
- Hash plan: `sha256(terraform show -json plan | jq -S 'del(.timestamp)')` lưu trong summary của run plan; apply so khớp với run gần nhất trên commit merge.
- Migration D1: `wrangler d1 migrations apply literaw-licenses-<env> --remote` trong job apply sau Terraform (Terraform chỉ tạo DB) — tránh `null_resource` phụ thuộc mạng lúc plan.
- Secret Worker (`ACTIVATION_SK`, `SUPPORT_TOKEN`, `ISSUER_PUBKEYS` không bí mật nhưng đặt chung): job `secrets` dùng `wrangler secret put` đọc từ GitHub Environment `infra`; không xuất hiện trong state.
### 2.3 Môi trường (DEC-142)
| Root | Dùng cho | Domain biến | Sentry | Dữ liệu |
|---|---|---|---|---|
| dev | thử module, mock | `dev.literaw.example` | `-dev` (tùy chọn) | rác, xóa được |
| staging | ENV-STG (08-qa), test update/license thật trước release | `staging.literaw.example` | `-staging` | license test (`kid kt` không dùng — dùng `k1` staging riêng) |
| prod | beta + stable (kênh khác nhau trong cùng stack — 06_ENV §1) | `var.domain` (BLK-003) | `-prod` | thật |
### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Directory per env (chọn) | State tách biệt, review dễ, quyền theo env |
| Terraform workspaces | Dễ apply nhầm env; không tách quyền token → loại |
| Terraform Cloud | Thêm nhà cung cấp/tài khoản; R2 backend đủ (04_INFRA §3) |
| Secret Worker qua Terraform | Giá trị vào state → **loại** (REQ-D05-15) |
| Pulumi/CDKTF | Không cần ngôn ngữ đầy đủ; team đã có tài liệu HCL |

## 3. Contracts
- `contracts/resources.md` — nguồn sự thật cho `plan_assert.py`.
- `contracts/infra.workflow.yml` — phác thảo workflow.
- `contracts/variables.tf.example` — biến chung.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Static (mọi PR) | fmt, validate 4 root, tflint, trivy, grep domain cứng | TC-INT-INFRA-001, TC-INT-INFRA-002, TC-INT-INFRA-007 |
| Plan assert | bucket/domain/TLS/cache/lifecycle/Worker/binding/rate limit/Sentry; không secret | TC-INT-INFRA-003, TC-INT-INFRA-004, TC-INT-INFRA-006 |
| Gate an toàn | destroy/replace prod; reviewer; hash plan | TC-INT-INFRA-008, TC-INT-INFRA-009 |
| Vận hành (staging) | backup D1 + restore; drift; notification 5xx; diễn tập runbook | TC-INT-INFRA-005, TC-INT-INFRA-010, TC-INT-INFRA-012 |
| Bí mật | gitleaks plan/log/state; token plan không apply được | TC-INT-INFRA-011 |
| Perf/chi phí | thời gian job; hóa đơn tháng | TC-PERF-INFRA-001, TC-PERF-INFRA-002 |

## 5. Rollout
- S8 tuần 1: bootstrap state + dev + `infra-static` bắt buộc (required check khi đụng `infra/**`).
- S8 tuần 2: staging đầy đủ (R2, Worker update/license từ D03/D04 bản đầu, D1, Sentry); diễn tập runbook.
- S9 (Beta): prod apply; domain thật khi BLK-003 đóng — trước đó prod dùng domain tạm do PO cấp.
- Cập nhật `09-devops/04_INFRA_TERRAFORM.md` (env, hostname, token) qua PR tài liệu khi spec Review.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Provider Cloudflare v5 thiếu/đổi resource (rate limit, cache rule, D1) | TB | Spike 0,5 ngày ở T-D05-02; fallback `wrangler`/API trong job apply, ghi rõ trong RUNBOOK |
| Apply nhầm prod | Thấp | Env tách root + reviewer + hash plan + `prevent_destroy` |
| Chi phí vượt ước tính | Thấp | Notification billing Cloudflare/Sentry; số liệu thật sau tháng đầu |
| Lộ token apply | TB | Token tách phạm vi, xoay 6 tháng (06_ENV), audit log |
