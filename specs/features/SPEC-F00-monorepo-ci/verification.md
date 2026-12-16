---
id: VER-F00
spec: SPEC-F00
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-F00

> Skeleton: điền khi thực hiện T-F00-18. Ô `…` = chưa đo. Không điền số ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F00-01 | REQ-F00-01, 02, 03 | TC-INT-FND-001, TC-INT-FND-002 | … | … |
| AC-F00-02 | REQ-F00-02 | TC-UNIT-FND-001 | … | … |
| AC-F00-03 | REQ-F00-04 | TC-INT-FND-003 | … | PR canary #… |
| AC-F00-04 | REQ-F00-05 | TC-UNIT-FND-002, TC-UNIT-FND-003 | … | … |
| AC-F00-05 | REQ-F00-06 | TC-UNIT-FND-004, TC-UNIT-FND-005 | … | … |
| AC-F00-06 | REQ-F00-07 | TC-UNIT-FND-006 | … | … |
| AC-F00-07 | REQ-F00-08, 09 | TC-UNIT-FND-007, TC-INT-FND-004 | … | … |
| AC-F00-08 | REQ-F00-10, 11 | TC-UNIT-FND-008, TC-UNIT-FND-009 | … | … |
| AC-F00-09 | REQ-F00-12 | TC-UNIT-FND-010, TC-UNIT-FND-011 | … | … |
| AC-F00-10 | REQ-F00-13 | TC-UNIT-FND-012 | … | … |
| AC-F00-11 | REQ-F00-14 | TC-INT-FND-005 | … | … |
| AC-F00-12 | REQ-F00-15, 16 | TC-UNIT-FND-013, TC-UNIT-FND-014 | … | … |
| AC-F00-13 | REQ-F00-17 | TC-INT-FND-006 | … | … |
| AC-F00-14 | REQ-F00-18, 20 | TC-INT-FND-007 | … | … |
| AC-F00-15 | REQ-F00-19 | TC-E2E-FND-001 | … | biên bản dev #1, #2 |
| AC-F00-16 | REQ-F00-04 | TC-PERF-FND-001 | … | … |
| (dogfood) | REQ-F00-05…07 | TC-INT-FND-008 | … | speclint trên SPEC-F00…F03 |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| `pr.yml` cache nóng p50 / p95 (10 lần) | ≤ 12 / ≤ 15 phút | … / … | GitHub-hosted | … |
| `pr.yml` cache lạnh | ≤ 25 phút | … | GitHub-hosted | … |
| `spec-gate.yml` | ≤ 3 phút | … | ubuntu-latest | … |
| `win-smoke` | ≤ 20 phút | … | windows-latest (image: …) | … |
| `win-nsis-smoke` (tham khảo) | ghi nhận | … | windows-latest | — |
| `speclint check` toàn repo | ≤ 10 s | … | ubuntu-latest | … |
| `pnpm i18n:check` (5.000 key fixture) | ≤ 5 s | … | ubuntu-latest | … |
| Dựng môi trường WSL (dev #1 / #2) | ≤ 60 phút | … / … | máy dev (CPU/RAM: …) | … |
| False-positive speclint trên F00–F03 | 0 | … | — | … |

Ghi nhận phiên bản: Rust toolchain …, Node …, pnpm …, cargo-deny …, cargo-nextest …, Tauri crate …, `@tauri-apps/cli` …, image `windows-latest` …, `ubuntu-latest` ….

## 3. Golden/Ảnh
- n/a. Ảnh chụp cửa sổ trống `literaw-app` (vi/en) từ `pnpm tauri dev` (WSLg) và từ `.exe` NSIS smoke (Windows 11): …

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`app.shell.placeholder.label`)  - [ ] i18n-check xanh trên locales hiện tại (766 key)  - [ ] tooltip: n/a (rule ở mức warn)  - [ ] guide: n/a  - [ ] a11y: n/a

## 5. Hiến chương
- [ ] Điều 5.1 (không hardcode) — lint hoạt động
- [ ] Điều 6.1 (tooltip key) — kiểm locale hoạt động (warn)
- [ ] Điều 8.1–8.3 (license gate crate + model) — deny + models gate hoạt động
- [ ] Điều 13.1 (spike không merge, spec Approved bị khóa) — branch-policy + locked hoạt động
- [ ] Điều 12 — CI không chạy self-hosted cho PR fork; secrets chỉ trong Environments

## 6. Vấn đề tồn đọng & ngoại lệ
- Repo URL: …
- Câu hỏi mở Q1–Q8 đã giải quyết thế nào: …
- Dependency tooling ngoài BOM đã thêm (tên, license, PR cập nhật BOM): …
- Rule đang ở mức `warn` và ngày dự kiến chuyển `error`: …

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
