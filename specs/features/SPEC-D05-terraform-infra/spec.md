---
id: SPEC-D05
title: Hạ tầng tùy chọn bằng Terraform (R2, CDN, Worker, D1/KV, Sentry) + CI validate/plan
status: Approved
version: 0.2
owner: QA/Release Engineer (A/R) · Tech Lead (C) · Legal (C — vị trí dữ liệu) · PM (I — chi phí)
refs:
  fr: [FR-184, FR-188, FR-193]
  us: [US-109, US-111, US-113]
  nfr: [NFR-046, NFR-048, NFR-041, NFR-043]
  adr: [ADR-009, ADR-010]
  risk: [RISK-013]
  blk: [BLK-003, BLK-011]
  imp: [IMP-FND-010, IMP-UPD-002]
---
# SPEC-D05 — Terraform infra (R2, CDN, Worker, Sentry)

> Hiến chương Điều 1.1–1.2 (app chạy không cần server; hạ tầng chỉ phục vụ dịch vụ tùy chọn), 1.4, 12.3. Tài liệu nguồn: `09-devops/04_INFRA_TERRAFORM.md`, `06_ENVIRONMENTS_SECRETS.md`, `05_OBSERVABILITY.md` §5–6, `01_CI_CD.md` §4, §7; quyết định DEC-029 (placeholder domain), DEC-141..DEC-143 (chốt khi viết spec này).

## 1. Bối cảnh & mục tiêu
LiteRAW offline-first nhưng cần một lớp dịch vụ phụ trợ nhỏ: phân phối installer/model qua CDN (SPEC-D01, M02), manifest cập nhật (SPEC-D03), API kích hoạt license (SPEC-D04), nhận crash report opt-in (SPEC-D06). Team 1–2 người vận hành nên hạ tầng phải **tái tạo được từ mã**, **rẻ** (ước tính 5–35 USD/tháng, 04_INFRA §9), **không giữ dữ liệu cá nhân thừa** và **không bao giờ là điểm chết** của app (Worker sập → app vẫn chạy). Spec này mô tả Terraform cho Cloudflare (R2, custom domain/CDN, Worker routes, D1, KV, rate limit) và Sentry, cùng pipeline CI `fmt → validate → tflint → trivy → plan` trên PR và `apply` thủ công có duyệt.

## 2. Phạm vi
- Trong phạm vi:
  - `infra/modules/{cf_r2, cf_worker, cf_d1_kv, cf_dns_cdn, sentry}`; roots `infra/envs/{dev,staging,prod}` (DEC-142) + `infra/envs/bootstrap` (bucket state).
  - Bucket R2: releases, models, d1-backup theo môi trường; custom domain + cache rule; lifecycle bản beta/nightly.
  - Worker resource + route + binding (R2, KV, D1) cho `update` (SPEC-D03) và `license` (SPEC-D04); mã Worker do D03/D04 sở hữu, D05 chỉ triển khai artefact đã build.
  - D1 `literaw-licenses-<env>` + migration áp từ `workers/license/schema.sql`; KV `literaw-config-<env>` (rollout, blocked_versions, CRL).
  - Rate limiting rule cho `api.<domain>`; cron export D1 → R2 hằng tuần.
  - Sentry: project theo env, DSN key, alert rule (05_OBS §6), cấu hình scrub phía server.
  - Workflow `infra.yml` (DEC-143): `terraform fmt -check`, `validate`, `tflint`, `trivy config`, `plan` (artefact + tóm tắt), kiểm drift hằng tuần bằng plan. Người vận hành chạy `apply` ngoài CI.
  - Runbook vận hành (04_INFRA §10) cập nhật theo tài nguyên thực.
- **Ngoài phạm vi (Out of scope):**
  - Mã nguồn Worker `update`/`license` (SPEC-D03, SPEC-D04); nội dung manifest/CRL.
  - PostHog/telemetry backend — chỉ tạo khi Q-21 + DEC-147 cho phép (SPEC-D06 quyết định; D05 để module `posthog_proxy` sau cờ `enable_telemetry = false`).
  - Phương án AWS (04_INFRA §11), Terraform Cloud; DNS registrar và mua domain (BLK-003).
  - Trang web marketing, cổng thanh toán (Q-22).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D05-01 | Ubiquitous | Hạ tầng SHALL được mô tả hoàn toàn bằng Terraform trong `infra/` theo cấu trúc `modules/` + `envs/{bootstrap,dev,staging,prod}`; mỗi env `dev`, `staging`, `prod` SHALL có state riêng (`<env>/terraform.tfstate`) trong bucket R2 `literaw-tfstate` (S3 backend, `use_lockfile = true`); bootstrap giữ state cục bộ. | 04_INFRA §2–3, DEC-142 |
| REQ-D05-02 | Ubiquitous | Phiên bản Terraform SHALL được ghim (`required_version = "~> 1.10"`, tệp `.terraform-version`), provider ghim theo `~>` và `.terraform.lock.hcl` commit với hash cho `linux_amd64` và `windows_amd64`. | 04_INFRA §3, DEC-143 |
| REQ-D05-03 | Ubiquitous | Tên miền SHALL là biến `domain` (không hardcode trong module); hostname dịch vụ SHALL là biến có mặc định `dl`, `models`, `updates`, `api`, `t`; giá trị dev/staging dùng `literaw.example`-style placeholder cho tới khi BLK-003 đóng. | DEC-029, DEC-141 |
| REQ-D05-04 | Ubiquitous | Mỗi env SHALL tạo bucket `literaw-releases-<env>`, `literaw-models-<env>`, `literaw-d1-backup-<env>` (biến `r2_location`, mặc định `apac`), custom domain `dl.`/`models.` với TLS tối thiểu 1.2; bucket SHALL không bật public `r2.dev` URL. | 04_INFRA §4, 07_SEC §2 |
| REQ-D05-05 | Ubiquitous | Cache rule SHALL đặt: đường dẫn có phiên bản (`/v*/…`, `/models/<id>/<ver>/…`) `Cache-Control: public, max-age=31536000, immutable`; manifest cập nhật và CRL `max-age ≤ 60` (manifest) / `≤ 86400` (CRL); lifecycle SHALL xóa object tiền tố `nightly/`, `beta/` sau 30 ngày, giữ `stable/` vô thời hạn. | 04_INFRA §4, 03_AUTO_UPDATE |
| REQ-D05-06 | Ubiquitous | Module `cf_worker` SHALL triển khai Worker `literaw-update-<env>` và `literaw-license-<env>` từ artefact `workers/*/dist/index.js` đã build, route `updates.<domain>/*` và `api.<domain>/*`, binding R2/KV/D1 theo bảng `contracts/resources.md`; Terraform SHALL không chứa giá trị secret của Worker (người vận hành đặt bằng `wrangler secret put` ngoài CI). | 04_INFRA §5, 06_ENV §2 |
| REQ-D05-07 | Ubiquitous | Worker `license` ở staging/prod SHALL tắt Workers Logs/Logpush hoặc chỉ giữ trường không định danh (không IP, không User-Agent, không body); rate limit rule SHALL giới hạn `api.<domain>/v1/*` 60 yêu cầu/phút/IP ở biên (không lưu IP vào kho dữ liệu của dự án). | REQ-D04-20, NFR-048, 05_OBS §1 |
| REQ-D05-08 | Event | WHEN cron hằng tuần (Chủ nhật 19:00 UTC) chạy, Worker `license` SHALL export D1 thành tệp SQL nén vào `literaw-d1-backup-<env>/YYYY/WW.sql.gz`, giữ 12 bản gần nhất (lifecycle 90 ngày). | 04_INFRA §10 |
| REQ-D05-09 | Ubiquitous | Vùng Sentry SHALL lấy từ biến `sentry_region` (mặc định EU). Module `sentry` SHALL tạo project `literaw-desktop-<env>` (platform `native`), 1 DSN key, alert "crash-free sessions < 99% (≥ 100 phiên, bản mới)" và "issue mới ảnh hưởng > 5% người dùng", và SHALL bật scrub phía server (data scrubber, scrub IP, không lưu IP); DSN chỉ xuất qua output `sensitive`. Nếu provider thiếu cờ scrub, QA/Release Engineer SHALL cấu hình thủ công và ghi checklist trước khi bật DSN. | 05_OBS §2, §6, 04_INFRA §6 |
| REQ-D05-10 | Event | WHEN một PR thay đổi `infra/**` hoặc `workers/**`, workflow `infra.yml` SHALL chạy `terraform fmt -check -recursive`, `terraform init -backend=false` + `validate` cho mọi root, `tflint` (ruleset terraform recommended) và `trivy config` (mức HIGH/CRITICAL = fail); job SHALL không cần secret và chạy được cho PR từ fork. | IMP-FND-010, 01_CI_CD §7 |
| REQ-D05-11 | Event | WHEN PR không đến từ fork thay đổi `infra/**`, workflow SHALL chạy `terraform plan -lock=false` cho `staging` và `prod` bằng token Cloudflare **chỉ đọc** (environment `infra-plan`), đính plan dạng văn bản đã lọc output nhạy cảm làm artefact và tóm tắt (add/change/destroy) vào job summary. | DEC-143, 06_ENV §3 |
| REQ-D05-12 | Unwanted | IF plan có thao tác `destroy` hoặc `replace` trên bucket R2, D1 database hoặc custom domain ở `prod` THEN workflow SHALL fail với thông báo yêu cầu nhãn PR `infra-destroy-approved` và resource đó SHALL có `lifecycle { prevent_destroy = true }`. | 04_INFRA §10 |
| REQ-D05-13 | Event | WHEN triển khai một env, Release Engineer SHALL tự chạy lại plan và so hash với plan được người khác duyệt, rồi tự chạy `terraform apply` trên plan đó ngoài CI sau khi đóng cổng §10. SHALL apply staging thành công trước prod cho cùng thay đổi. | DEC-143, 04_INFRA §8, IMP-UPD-002 |
| REQ-D05-14 | Event | WHEN job drift hằng tuần (trong `nightly.yml`) chạy `terraform plan -detailed-exitcode` cho prod, IF exit code = 2 THEN hệ thống SHALL mở/ cập nhật issue `infra-drift` kèm tóm tắt thay đổi (không giá trị nhạy cảm). | 04_INFRA §10 |
| REQ-D05-15 | Ubiquitous | State, plan artefact và log CI SHALL không chứa token API, khóa R2, khóa riêng ký (license/updater) hay webhook secret; người vận hành SHALL kiểm `gitleaks` trên plan văn bản, log và state trước khi áp dụng; phát hiện secret SHALL chặn apply; bucket `literaw-tfstate` SHALL bật versioning (hoặc sao lưu object) và chỉ token plan được đọc và tài khoản vận hành apply được ghi. | 06_ENV §2–3, 04_INFRA §8 |
| REQ-D05-16 | Ubiquitous | Token Cloudflare SHALL tách 3 phạm vi: `plan` (chỉ đọc), `apply` (sửa tài nguyên dự án), `publish` (ghi bucket releases/models — SPEC-D03/M02); không token nào có quyền account-wide ngoài phạm vi cần. | 06_ENV §3 |
| REQ-D05-17 | Unwanted | IF Worker `update` hoặc `license` lỗi 5xx > 1% trong 15 phút THEN Cloudflare notification SHALL gửi tới kênh cảnh báo P2; app SHALL không bị ảnh hưởng (yêu cầu phía client thuộc D03/D04). | 05_OBS §6 |
| REQ-D05-18 | Ubiquitous | Runbook `infra/RUNBOOK.md` SHALL mô tả: bootstrap state, tạo env mới, rollback Worker (`wrangler rollback`), chặn rollout (KV `rollout_percent=0`), khôi phục D1 từ backup, xoay token, xử lý cert custom domain — mỗi mục có lệnh cụ thể và thời gian mục tiêu. | 04_INFRA §10 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D05-01** (REQ-D05-01, -02) — Given repo sạch, When chạy `terraform -chdir=infra/envs/<env> init -backend=false && terraform validate` cho 4 root, Then cả 4 thành công với Terraform 1.10.x; `.terraform.lock.hcl` có hash 2 nền tảng; `required_version` khớp `.terraform-version`.
  - Kiểm chứng: TC-INT-INFRA-001
- **AC-D05-02** (REQ-D05-03) — Given mã `infra/modules/**`, When grep tên miền cố định (`literaw\.(vn|app)`), Then 0 kết quả; đổi biến `domain` trong `staging.tfvars` làm plan đổi mọi hostname tương ứng.
  - Kiểm chứng: TC-INT-INFRA-002
- **AC-D05-03** (REQ-D05-04, -05) — Given plan staging, When đọc JSON plan (`terraform show -json`), Then có 3 bucket/env, custom domain `min_tls = "1.2"`, không resource bật `r2.dev`, cache rule và lifecycle đúng bảng `contracts/resources.md` (kiểm bằng script `infra/tests/plan_assert.py` / OPA không bắt buộc).
  - Kiểm chứng: TC-INT-INFRA-003
- **AC-D05-04** (REQ-D05-06, -07) — Given plan, Then Worker script/route/binding đúng bảng; không attribute nào trong plan chứa giá trị secret (biến `sensitive` hoặc không có); `license` prod có logs tắt; rate limit rule tồn tại với ngưỡng 60/phút.
  - Kiểm chứng: TC-INT-INFRA-003, TC-INT-INFRA-004
- **AC-D05-05** (REQ-D05-08) — Given staging có D1 mẫu 10 license, When kích hoạt cron thủ công (`wrangler dev --test-scheduled`), Then object `…/YYYY/WW.sql.gz` xuất hiện, khôi phục vào D1 trống cho số dòng bằng nhau.
  - Kiểm chứng: TC-INT-INFRA-005
- **AC-D05-06** (REQ-D05-09) — Given plan staging, Then có project `literaw-desktop-staging`, key DSN output `sensitive = true`, 2 alert rule theo vùng cấu hình; checklist thủ công xác nhận scrub IP và data scrubber bật trong Sentry UI.
  - Kiểm chứng: TC-INT-INFRA-006
- **AC-D05-07** (REQ-D05-10) — Given PR từ fork sửa `infra/modules/cf_r2/main.tf` thêm lỗi định dạng và bucket public, When CI chạy, Then job `infra-static` fail ở `fmt` và `trivy`/`tflint`; không bước nào đòi secret.
  - Kiểm chứng: TC-INT-INFRA-007
- **AC-D05-08** (REQ-D05-11, -12) — Given PR nội bộ đổi tên bucket prod (replace), When CI chạy plan, Then job plan fail, ghi lý do chặn destroy/replace và yêu cầu nhãn `infra-destroy-approved`; `prevent_destroy` có mặt trên bucket/D1/domain prod.
  - Kiểm chứng: TC-INT-INFRA-008
- **AC-D05-09** (REQ-D05-13) — Given người A chuẩn bị apply prod, When chưa có người khác duyệt hoặc hash plan đổi, Then không được apply. Khi đã duyệt đúng hash, A tự chạy apply staging trước prod ngoài CI.
  - Kiểm chứng: TC-INT-INFRA-009
- **AC-D05-10** (REQ-D05-14) — Given sửa tay 1 cache rule prod trên dashboard staging-clone, When job drift chạy, Then issue `infra-drift` được tạo/cập nhật, nội dung không có giá trị sensitive.
  - Kiểm chứng: TC-INT-INFRA-010
- **AC-D05-11** (REQ-D05-15, -16) — Given plan artefact, log CI 10 lần chạy gần nhất và tệp state staging tải về, When chạy `gitleaks` + regex token Cloudflare/R2/`LRSK1-`, Then 0 phát hiện; token `plan` thử `apply` → 403.
  - Kiểm chứng: TC-INT-INFRA-004, TC-INT-INFRA-011
- **AC-D05-12** (REQ-D05-17, -18) — Given staging, When giả lập Worker trả 5xx 2% trong 15 phút, Then notification đến kênh P2; diễn tập runbook "rollback Worker" và "khôi phục D1" hoàn tất ≤ 15 phút mỗi mục, ghi thời gian thực tế vào verification.
  - Kiểm chứng: TC-INT-INFRA-012

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian job `infra-static` (fmt/validate/lint/trivy) | ≤ 3 phút | thời gian CI | TC-PERF-INFRA-001 |
| Thời gian job `plan` 2 env | ≤ 5 phút | thời gian CI | TC-PERF-INFRA-001 |
| Chi phí hạ tầng prod | ≤ 35 USD/tháng ở 5 000 người dùng (04_INFRA §9) — **cần kiểm bảng giá hiện hành** | hóa đơn tháng đầu beta | TC-PERF-INFRA-002 |
| Ảnh hưởng lên app khi hạ tầng sập | 0 tính năng lõi bị chặn | TC của D03/D04 (mock 5xx) | TC-INT-INFRA-012 |
| RTO khôi phục Worker / D1 | ≤ 15 phút / ≤ 60 phút | diễn tập runbook | TC-INT-INFRA-012 |
| RAM/VRAM/Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Không có UI trong app. Không có key i18n mới. Chuỗi hiển thị người dùng sinh từ Worker (nếu có) thuộc D03/D04.
- Tài liệu: `infra/README.md` (tiếng Việt, kèm lệnh), `infra/RUNBOOK.md`; `09-devops/04_INFRA_TERRAFORM.md` ghi tên env, hostname và phạm vi token.
- A11y: không áp dụng.

## 7. Dữ liệu & hợp đồng
- `contracts/resources.md` — bảng tài nguyên/biến/output theo env, binding Worker, cache rule, lifecycle, rate limit, alert.
- `contracts/infra.workflow.yml` — phác thảo `.github/workflows/infra.yml`.
- `contracts/variables.tf.example` — biến chung các root (kiểu, mặc định, `sensitive`).
- Không có IPC/sidecar. Endpoint công khai: `dl.`, `models.`, `updates.`, `api.` (+ `t.` nếu D06 bật) dưới `var.domain`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-D03 (artefact Worker `update`, schema KV manifest), SPEC-D04 (Worker `license`, `contracts/worker-d1.sql`, rate limit), SPEC-D06 (có tạo `t.<domain>` hay không; vùng dữ liệu Sentry), SPEC-F00 (`nightly.yml`, quy ước workflow DEC-006), BLK-003 (domain).
- Rủi ro: provider `cloudflare/cloudflare` v5 đổi tên resource/attribute nhanh (04_INFRA §3) → ghim minor, nâng cấp bằng PR riêng có plan "no changes".
- Rủi ro: vị trí dữ liệu (Sentry US/EU, R2 `apac`, D1) và nghĩa vụ theo Luật 91/2025/QH15, NĐ 356/2025, Luật An ninh mạng 116/2025 (BLK-011, CHK-LEG-CYBER) → Q-21; Terraform giữ vùng là biến để đổi không sửa module.
- Rủi ro: plan cần token đọc → PR từ fork chỉ có static check (chấp nhận).
- Công cụ ngoài BOM chạy trong CI (không phân phối): `tflint` (MPL-2.0), `trivy` (Apache-2.0), Terraform (BUSL-1.1 — chỉ dùng nội bộ CI, không phân phối; xem Q-D05-02).

## 9. Câu hỏi mở

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02 (CHG-0115, DEC-182).

- [x] Q-D05-01 — Theo DEC-142: roots `dev`, `staging`, `prod` và root `bootstrap` riêng. Beta là kênh trong stack prod.
- [x] Q-D05-02 (kỹ thuật) — Terraform `~> 1.10`, CI nội bộ là nơi duy nhất chạy Terraform tự động; apply là thao tác nội bộ của người vận hành. Không phân phối.
- [x] Q-D05-03 (kỹ thuật) — Vùng là biến cấu hình; mặc định Sentry là EU.
- [x] Q-D05-04 — Theo DEC-143: CI chỉ làm fmt, validate, tflint, trivy và plan (kể cả kiểm drift). Người vận hành luôn tự chạy `terraform apply` ngoài CI sau khi một người khác duyệt hash plan.
- [x] Q-D05-05 — Nếu provider thiếu cờ scrub IP hoặc data scrubber, QA/Release Engineer cấu hình thủ công và lưu checklist (AC-D05-06).
- [x] Q-D05-06 — Dùng các hostname trong 04_INFRA và đồng bộ 07_SEC §2: `dl`, `models`, `updates`, `api`, `t` dưới domain cấu hình (DEC-141).

## 10. Cổng trước phát hành

Có thể viết HCL, dùng fixture và chạy kiểm tra CI. Chưa đóng cổng tương ứng thì chưa phát hành hay triển khai.

| Cổng mở | Chủ trì | Chặn |
|---|---|---|
| Q-D05-02 (pháp lý) — xác nhận điều kiện dùng Terraform BUSL-1.1 | Legal + Tech Lead | Lần triển khai hạ tầng thật đầu tiên, gồm bootstrap |
| Q-D05-03 (pháp lý) / BLK-011 — xác nhận vị trí xử lý/lưu dữ liệu Sentry, license và telemetry, nghĩa vụ chuyển dữ liệu | Legal + PM | Triển khai dịch vụ xử lý dữ liệu thật và bật dịch vụ ở Beta/GA |
| BLK-003 — pháp nhân, domain, tài khoản Cloudflare/Sentry và quyền vận hành | PO + QA/Release Engineer | Triển khai endpoint thật và phát hành Beta/GA dùng các endpoint đó |
