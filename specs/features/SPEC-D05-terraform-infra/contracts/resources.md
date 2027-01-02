# Tài nguyên hạ tầng — SPEC-D05 (nguồn sự thật cho `infra/tests/plan_assert.py`)

`<env>` ∈ {dev, staging, prod}; `<d>` = `var.domain`; hostname là biến (DEC-141) với mặc định dưới đây.

## 1. R2 & CDN
| Resource | Tên | Domain | Cache | Lifecycle | prevent_destroy (prod) |
|---|---|---|---|---|---|
| R2 bucket | `literaw-releases-<env>` | `dl.<d>` | `/stable/v*/**`, `/beta/v*/**`: `public, max-age=31536000, immutable` | `nightly/`, `beta/` xóa sau 30 ngày; `stable/` giữ | ✔ |
| R2 bucket | `literaw-models-<env>` | `models.<d>` | `/models/<id>/<ver>/**`: immutable 1 năm; `models.lock.json*`: `max-age=300` | không | ✔ |
| R2 bucket | `literaw-d1-backup-<env>` | — (không domain) | — | xóa sau 90 ngày | ✔ |
| R2 bucket | `literaw-tfstate` (bootstrap) | — | — | versioning/sao lưu | ✔ |
- Mọi custom domain: `min_tls = "1.2"`, `enabled = true`; **không** bật public `r2.dev`.
- Location: `apac` (biến `r2_location`, đổi theo Q-21).

## 2. Worker
| Script | Route | Binding | Cron | Logs |
|---|---|---|---|---|
| `literaw-update-<env>` | `updates.<d>/*` | R2 `RELEASES` → releases; KV `CONFIG` | — | dev: bật; staging/prod: tắt hoặc sampling không IP |
| `literaw-license-<env>` | `api.<d>/*` | D1 `DB` → `literaw-licenses-<env>`; KV `CONFIG` (CRL, cờ); R2 `BACKUP` → d1-backup | `0 19 * * SUN` (backup D1) | staging/prod: **tắt** (REQ-D05-07) |
- Secret (KHÔNG qua Terraform, đặt bằng `wrangler secret put`): `ACTIVATION_SK` (khóa kích hoạt, DEC-139), `SUPPORT_TOKEN`, `ISSUER_PUBKEYS` (công khai nhưng đặt cùng chỗ để xoay đồng bộ).
- KV `CONFIG` khóa: `rollout:<channel>`, `blocked_versions`, `crl` (chuỗi `LRC1.…`), `flags`.

## 3. D1
| DB | Schema | Migration |
|---|---|---|
| `literaw-licenses-<env>` | `specs/features/SPEC-D04-license-trial-activation/contracts/worker-d1.sql` → `workers/license/migrations/` | `wrangler d1 migrations apply --remote` do người vận hành chạy sau Terraform, ngoài CI |

## 4. Rate limit & thông báo
| Rule | Biểu thức | Ngưỡng | Hành động |
|---|---|---|---|
| `api-v1` | host = `api.<d>` và path bắt đầu `/v1/` | 60 req/phút/IP | block 60 s (429) |
| Notification `worker-5xx` | Worker `update`, `license` | > 1% 5xx trong 15 phút | email/webhook P2 |
| Notification `billing` | account | > 80% ngân sách tháng (biến `budget_usd`, mặc định 35) | email PM |

## 5. Sentry

Vùng lấy từ `sentry_region`, mặc định EU. Nếu provider thiếu cờ scrub, QA/Release Engineer đặt thủ công và ghi checklist trước khi bật DSN. Xem các cổng triển khai trong spec §10.
| Resource | Giá trị |
|---|---|
| Project | `literaw-desktop-<env>`, platform `native` |
| Key | `desktop-dsn` → output `sentry_dsn` (`sensitive = true`) |
| Alert 1 | crash-free sessions < 99% trên release mới (≥ 100 phiên) → P1 |
| Alert 2 | issue mới ảnh hưởng > 5% người dùng → P1 |
| Scrub | data scrubber bật, scrub IP bật, "Store native crash reports" bật (minidump chỉ khi người dùng tick — SPEC-D06) |
| Vùng | biến `sentry_region` (`eu` mặc định; có thể cấu hình `us`); cổng pháp lý vẫn mở |

## 6. Output (không sensitive trừ ghi chú)
`releases_bucket`, `models_bucket`, `hostnames` (map), `d1_database_id`, `kv_namespace_id`, `sentry_dsn` (sensitive).

## 7. Token (06_ENV §2, REQ-D05-16)
| Token | Quyền | Environment GH |
|---|---|---|
| `CF_TOKEN_PLAN` | đọc Zone/R2/Workers/D1/KV | `infra-plan` |
| `CF_TOKEN_APPLY` | sửa tài nguyên dự án (không account-wide) | `infra` |
| `R2_PUBLISH_*` | ghi `literaw-releases-*`, `literaw-models-*` | `production` (release.yml) |
| `SENTRY_TOKEN_INFRA` | project:admin trong org | `infra` |
