---
id: VER-F00
spec: SPEC-F00
status: Draft
date: 2026-12-16
---
# Báo cáo kiểm chứng — SPEC-F00

> Skeleton: điền khi thực hiện T-F00-18. Ô `…` = chưa đo. Không điền số ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F00-01 | REQ-F00-01, 02, 03 | TC-INT-FND-001, TC-INT-FND-002 | Pass (local, Ubuntu 24.04 container) | `cargo check --workspace` ok; `cargo tree -i tauri` = v2.13.1; `tools/check-crate-graph.sh` ok (12 crates, 17 edges); `pnpm install --frozen-lockfile` not re-run on clean clone |
| AC-F00-02 | REQ-F00-02 | TC-UNIT-FND-001 | Pass (local) | `speclint ci-lint` 0 findings on .github/workflows; fixtures bad-stable/bad-explicit fail (tools/speclint/tests/misc.rs) |
| AC-F00-03 | REQ-F00-04 | TC-INT-FND-003 | Not run | needs GitHub PR canary (T-F00-18 skipped) |
| AC-F00-04 | REQ-F00-05 | TC-UNIT-FND-002, TC-UNIT-FND-003 | Pass | tools/speclint/tests/check.rs (10 tests) |
| AC-F00-05 | REQ-F00-06 | TC-UNIT-FND-004, TC-UNIT-FND-005 | Pass | tests/check.rs tc_unit_fnd_004/005 |
| AC-F00-06 | REQ-F00-07 | TC-UNIT-FND-006 | Pass | tests/check.rs tc_unit_fnd_006 |
| AC-F00-07 | REQ-F00-08, 09 | TC-UNIT-FND-007, TC-INT-FND-004 | Partial: unit + temp-git-repo test pass | tests/check.rs tc_unit_fnd_007; tests/misc.rs tc_int_fnd_004 (SPEC_LOCKED with/without CHG); CI wiring not run |
| AC-F00-08 | REQ-F00-10, 11 | TC-UNIT-FND-008, TC-UNIT-FND-009 | Pass | tests/misc.rs tc_unit_fnd_008/009 |
| AC-F00-09 | REQ-F00-12 | TC-UNIT-FND-010, TC-UNIT-FND-011 | Partial: rules pass; real locales FAIL | tools/i18n-check tests 15/15; on real locales 2 PLACEHOLDER_MISMATCH ({ten} vs {name}, see §6) |
| AC-F00-10 | REQ-F00-13 | TC-UNIT-FND-012 | Pass | ui/tests/eslint/no-literal-ui-strings.test.ts (20 RuleTester cases); `pnpm lint` green on ui/ |
| AC-F00-11 | REQ-F00-14 | TC-INT-FND-005 | Pass | tools/tests/deny-fixture.test.sh: rexiv2 fixture fails licenses/bans; workspace `cargo deny check` ok. Advisory-fixture part not done |
| AC-F00-12 | REQ-F00-15, 16 | TC-UNIT-FND-013, TC-UNIT-FND-014 | Pass | tests/models.rs (7 tests) incl. contracts example |
| AC-F00-13 | REQ-F00-17 | TC-INT-FND-006 | Pass | tools/hooks/tests/run-tests.sh 19/19 |
| AC-F00-14 | REQ-F00-18, 20 | TC-INT-FND-007 | Not run | needs GitHub (branch-policy/pr-title are workflow shell steps) |
| AC-F00-15 | REQ-F00-19 | TC-E2E-FND-001 | Not run | manual, 2 devs on clean WSL |
| AC-F00-16 | REQ-F00-04 | TC-PERF-FND-001 | Not run | needs GitHub Actions |
| (dogfood) | REQ-F00-05…07 | TC-INT-FND-008 | Pass | `speclint check` reports 0 findings on SPEC-F00..F03 (files in SPEC-F0[0-3]*) |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| `pr.yml` cache nóng p50 / p95 (10 lần) | ≤ 12 / ≤ 15 phút | not measured | GitHub-hosted | n/a |
| `pr.yml` cache lạnh | ≤ 25 phút | not measured | GitHub-hosted | n/a |
| `spec-gate.yml` | ≤ 3 phút | not measured | ubuntu-latest | n/a |
| `win-smoke` | ≤ 20 phút | not measured | windows-latest | n/a |
| `win-nsis-smoke` (tham khảo) | ghi nhận | not measured | windows-latest | — |
| `speclint check` toàn repo | ≤ 10 s | 0.17–0.19 s (release binary, `check specs`, ~60 files) | container (Linux) | Yes |
| `pnpm i18n:check` (5.000 key fixture) | ≤ 5 s | 26 ms (5.000 keys, Vitest); real locales 12 ms | container (Linux) | Yes |
| Dựng môi trường WSL (dev #1 / #2) | ≤ 60 phút | not measured | — | n/a |
| False-positive speclint trên F00–F03 | 0 | 0 | — | Yes |

Ghi nhận phiên bản: Rust toolchain 1.97.0 (pinned), Node v22.23.5, pnpm 10.28.0 (spec says pnpm 9 — see §6), cargo-deny 0.22.3, cargo-nextest 0.9.154, Tauri crate 2.13.1, `@tauri-apps/cli` 2.13.1, svelte 5.61.1, vite 8.4.4, vitest 5.1.2, eslint 10.17.0, typescript 6.0.3 (7.x has unmet peer for svelte tooling), image `windows-latest` n/a, `ubuntu-latest` n/a. Local measurements: cold `cargo build -p literaw-app` (Tauri 2, dev profile, 17 min CPU) 4 m 52 s wall; `pnpm -C ui build` 0.8 s; `cargo clippy --workspace --all-targets` clean; `cargo nextest run --workspace` 23/23 pass; doc tests 11/11 (+12 speclint/other doc-less); `pnpm test` 36 pass (ui 21 incl. 20 ESLint RuleTester cases + 1 app smoke, i18n-check 15); hook tests 19/19; crate-graph tests ok; deny-fixture test ok.
## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q8: Coverage: bật gate (core ≥ 80%, `literaw-color` ≥ 90%) ở Sprint 2 sau baseline; xác nhận không dùng Codecov.
