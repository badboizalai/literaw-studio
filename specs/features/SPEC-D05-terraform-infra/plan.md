---
id: PLAN-D05
spec: SPEC-D05
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D05

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Hạ tầng chỉ phục vụ dịch vụ tùy chọn; sập không chặn app (REQ-D05-17, TC của D03/D04) |
| 1.2–1.4 Riêng tư | Đạt có điều kiện | Logs Worker license tắt, Sentry scrub IP; vùng Sentry cấu hình được, mặc định EU; cổng pháp lý tại spec §10 |
| 8 License | Cổng §10 đang mở | Terraform BUSL-1.1 dùng nội bộ (Q-D05-02); tflint MPL-2.0, trivy Apache-2.0 không phân phối |
| 10 Test-first | Đạt | Assert plan JSON viết cùng module; static check chặn merge |
| 12.3 Ký số / bí mật | Đạt | Không secret trong state/plan; token tách 3 phạm vi; khóa riêng không bao giờ ở hạ tầng |
| 13 Quy trình | Đạt | `apply` thủ công, người duyệt khác người chạy; không có apply trong CI |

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
### 2.2 Luồng CI và thao tác vận hành

- PR: `infra-static` chạy fmt, validate cả 4 root, tflint và trivy config, không cần secret. PR nội bộ chạy thêm plan staging/prod bằng token chỉ đọc; job plan chỉ công bố số thao tác add/change/destroy và hash của JSON plan chuẩn hóa (`jq -Sc 'del(.timestamp)'`). Giữ plan nhị phân và JSON trong phạm vi runner. Các thao tác init và đọc kết quả phục vụ kiểm tra và plan.
- Lịch tuần: plan chỉ đọc phát hiện drift và báo issue. Artefact Worker do luồng build D03/D04 chuẩn bị, dùng fixture khi kiểm cục bộ.
- Sau khi đóng cổng §10, QA/Release Engineer kiểm `plan_assert.py`, quét secret bằng `gitleaks`, lấy duyệt hash plan từ người khác, chạy lại plan và đối chiếu hash. Người vận hành tự chạy `terraform apply` trên plan đã xác minh, staging trước prod. Migration và `wrangler secret put` là bước vận hành ngoài CI.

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
| Static (mọi PR) | fmt, validate 4 root, tflint và trivy; kiểm domain cứng trong test hợp đồng | TC-INT-INFRA-001, TC-INT-INFRA-002, TC-INT-INFRA-007 |
| Plan assert | bucket/domain/TLS/cache/lifecycle/Worker/binding/rate limit/Sentry; không secret | TC-INT-INFRA-003, TC-INT-INFRA-004, TC-INT-INFRA-006 |
| Gate an toàn | destroy/replace prod; reviewer; hash plan | TC-INT-INFRA-008, TC-INT-INFRA-009 |
| Vận hành (staging) | backup D1 + restore; drift; notification 5xx; diễn tập runbook | TC-INT-INFRA-005, TC-INT-INFRA-010, TC-INT-INFRA-012 |
| Bí mật | gitleaks plan/log/state; token plan không apply được | TC-INT-INFRA-011 |
| Perf/chi phí | thời gian job; hóa đơn tháng | TC-PERF-INFRA-001, TC-PERF-INFRA-002 |

## 5. Rollout
- S8 tuần 1: chuẩn bị bootstrap state + dev, chỉ triển khai sau khi đóng cổng §10; `infra-static` bắt buộc (required check khi đụng `infra/**`).
- S8 tuần 2 (sau khi đóng cổng tương ứng ở spec §10): staging đầy đủ (R2, Worker update/license từ D03/D04 bản đầu, D1, Sentry); diễn tập runbook.
- S9 (Beta): người vận hành apply prod sau staging và sau khi đóng cổng tương ứng ở spec §10.
- Runbook và 04_INFRA ghi các bước vận hành thực tế sau triển khai.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Provider Cloudflare v5 thiếu/đổi resource (rate limit, cache rule, D1) | TB | Spike 0,5 ngày ở T-D05-02; fallback `wrangler`/API do người vận hành chạy, ghi rõ trong RUNBOOK |
| Apply nhầm prod | Thấp | Env tách root + reviewer + hash plan + `prevent_destroy` |
| Chi phí vượt ước tính | Thấp | Notification billing Cloudflare/Sentry; số liệu thật sau tháng đầu |
| Lộ token apply | TB | Token tách phạm vi, xoay 6 tháng (06_ENV), audit log |
