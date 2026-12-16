---
id: TASKS-F00
spec: SPEC-F00
status: Active
---
# Tasks — SPEC-F00

Quy ước: 1 task = 1 PR nhỏ (≤ 1 ngày agent, ≤ ~400 dòng diff). Routing theo `docs/14-spec-driven/01_SDD_METHODOLOGY.md` §7.2: Opus = spec/plan/review/debug khó; Sonnet = implement; Haiku = test boilerplate/i18n/cơ học; `human` = việc cần quyền/quyết định người. Leo thang: fail 2 lần → lên một bậc kèm log.

**DoD chung (áp cho mọi task, ngoài DoD riêng):** fmt + clippy `-D warnings` + lint sạch; test liên quan xanh; không sửa spec Approved; cập nhật trạng thái task này + `verification.md` (dòng TC liên quan); PR title `T-F00-nn: …`.

## Đồ thị phụ thuộc
```mermaid
flowchart LR
  01-->02-->03
  02-->04 & 05 & 16
  03-->05
  05-->06
  02-->07-->08-->09
  07-->10
  07-->13
  02-->11-->12
  17-->07
  09 & 10 & 11 & 13-->14
  02-->15
  14 & 06 & 12 & 15 & 16-->18
```

## T-F00-01 — Tạo repo GitHub, branch protection tạm, Projects board
- **Refs:** REQ-F00-04, REQ-F00-18, IMP-FND-001
- **Depends:** —
- **Files (phạm vi được sửa):** cài đặt GitHub (không phải file); `README.md`, `LICENSE` (LicenseRef-Proprietary), `.gitignore`, `.editorconfig`
- **Mô tả:** Tạo org/repo private, bật squash-merge only + "PR title làm commit message", tag protection `v*`, environment `production` (approval thủ công), Projects board cột Todo/Doing/Review/Done. Branch protection chỉ "require PR" (chưa require checks — bật ở T-F00-18).
- **Routing:** model=human · agent=— (Tech Lead)
- **Test trước:** —
- **DoD:**
  - [ ] Repo tồn tại, 2+ thành viên có quyền phù hợp; ghi URL vào `verification.md` §6
  - [ ] Squash-only + tag protection bật
- **Trạng thái:** Skipped (needs GitHub, human)
- **Chi phí agent (ghi sau):** —

## T-F00-02 — Cargo workspace + toolchain ghim + crate skeleton
- **Refs:** REQ-F00-01, REQ-F00-02, AC-F00-01, IMP-FND-001
- **Depends:** T-F00-01
- **Files (phạm vi được sửa):** `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `rustfmt.toml`, `clippy.toml`, `crates/literaw-*/{Cargo.toml,src/lib.rs,README.md}` (12 crate theo 01_REPO_STRUCTURE §1, trừ `literaw-app`), `tools/speclint/{Cargo.toml,src/main.rs}` (stub), `tools/check-crate-graph.sh`
- **Mô tả:** `[workspace] members = ["crates/*", "tools/speclint"]`, `[workspace.package]` (edition/rust-version theo quyết định Q4), `[workspace.lints]` như 01_REPO_STRUCTURE §3; `#![forbid(unsafe_code)]` cho crate không thuộc danh sách unsafe. Chỉ khai báo `[workspace.dependencies]` thực dùng ở Sprint 0 (serde, thiserror, anyhow) — phiên bản theo BOM. Script kiểm đồ thị crate theo §2 (không vòng, chỉ mũi tên cho phép).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FND-001 (script `check-crate-graph.sh` fail khi thêm cạnh cấm `literaw-color → literaw-core`)
- **DoD:**
  - [x] `cargo check --workspace --locked` xanh trên WSL
  - [x] `check-crate-graph.sh` xanh; fixture cạnh cấm làm fail
  - [x] README mỗi crate 3–5 dòng (NFR-063)
- **Trạng thái:** Done

## T-F00-03 — pnpm workspace + `ui/` Svelte 5 + `literaw-app` Tauri 2 cửa sổ trống
- **Refs:** REQ-F00-01, REQ-F00-03, AC-F00-01, IMP-UI-001 (phần scaffold)
- **Depends:** T-F00-02
- **Files (phạm vi được sửa):** `package.json`, `pnpm-workspace.yaml`, `.npmrc`, `.nvmrc`, `ui/**` (scaffold Vite + Svelte 5 + TS, không SvelteKit), `crates/literaw-app/**` (`tauri.conf.json`, `capabilities/default.json`, `src/main.rs`, `build.rs`, `icons/`), `locales/vi.json`, `locales/en.json` (chỉ thêm `app.shell.placeholder.label`)
- **Mô tả:** Tauri `= "2"` + plugin `^2`; `@tauri-apps/cli`/`api` `^2`; `packageManager: pnpm@9.x` (corepack). Cửa sổ hiển thị chuỗi lấy từ locale JSON (import tĩnh tạm, Paraglide để SPEC-F05). CSP chặt mặc định (NFR-044) — không tải script ngoài.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-INT-FND-002 (`cargo tree -i tauri --depth 0` khớp `^2\.`; Vitest smoke render App)
- **DoD:**
  - [ ] `pnpm tauri dev` mở cửa sổ trên WSLg; `pnpm check` + `pnpm test` xanh
  - [x] Không chuỗi hardcode trong `ui/src` (kiểm thủ công trước khi có T-F00-12)
  - [x] vi+en có key mới
- **Trạng thái:** Done (local; `pnpm tauri dev` GUI not launched)

## T-F00-04 — `deny.toml` + cargo-deny/cargo-audit cục bộ
- **Refs:** REQ-F00-14, AC-F00-11, NFR-043
- **Depends:** T-F00-02
- **Files (phạm vi được sửa):** `deny.toml`, `tools/ci/deny-fixture/` (crate tạm thời chỉ dùng trong test, `publish=false`, không thuộc workspace mặc định)
- **Mô tả:** Chép `contracts/deny.toml`, đối chiếu key với `cargo deny init` của phiên bản ghim (BOM: 0.22.x). Test: workspace phụ trong `tools/ci/deny-fixture` phụ thuộc `rexiv2` → `cargo deny --manifest-path … check licenses bans` phải fail.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-FND-005
- **DoD:**
  - [x] `cargo deny check` xanh trên workspace thật
  - [x] Fixture GPL làm fail đúng mã lỗi
- **Trạng thái:** Done

## T-F00-05 — Workflow `pr.yml` (fmt, clippy, test, web, deny, win-smoke, pr-ok)
- **Refs:** REQ-F00-02, REQ-F00-04, AC-F00-02, AC-F00-03, IMP-FND-002
- **Depends:** T-F00-03, T-F00-04
- **Files (phạm vi được sửa):** `.github/workflows/pr.yml`, `.config/nextest.toml` (profile `ci`)
- **Mô tả:** Chép `contracts/ci/pr.yml`; xác minh phiên bản action hiện hành; `paths-filter` (thêm vào danh mục tooling — license gate); job aggregator `pr-ok`. Ghi image `windows-latest` thực tế.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FND-003 (PR canary trong repo: 4 lỗi cố ý → đúng 4 job đỏ; xem T-F00-18)
- **DoD:**
  - [ ] PR sạch: mọi job xanh; thời gian ghi vào verification
  - [ ] Không có `@stable` (sẽ được `ci-lint` kiểm ở T-F00-14)
- **Trạng thái:** Written + YAML-validated; not run (needs GitHub Actions)

## T-F00-06 — Job tùy chọn `win-nsis-smoke` (build NSIS chưa ký, artifact)
- **Refs:** REQ-F00-04, IMP-FND-003, ADR-009
- **Depends:** T-F00-05
- **Files (phạm vi được sửa):** `.github/workflows/win-nsis-smoke.yml`
- **Mô tả:** `workflow_dispatch` + nightly: `pnpm tauri build --bundles nsis` (per-user, vi+en, WebView2 `downloadBootstrapper`), upload artifact 7 ngày. Không ký. Không nằm trong required checks.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-FND-002 (ghi thời gian build)
- **DoD:**
  - [ ] Artifact `.exe` cài được trên Windows 11 sạch, mở cửa sổ trống (QA xác nhận ảnh chụp)
- **Trạng thái:** Written + YAML-validated; not run (needs windows-latest)

## T-F00-07 — speclint: khung CLI + front-matter + template sections + ID pattern
- **Refs:** REQ-F00-05, AC-F00-04
- **Depends:** T-F00-02, T-F00-17
- **Files (phạm vi được sửa):** `tools/speclint/**`, `tools/speclint/speclint.rules.yaml`
- **Mô tả:** Subcommand `check`; nạp `speclint.rules.yaml` (từ `contracts/`); parse front-matter (quyết định: parser tối giản tự viết **hoặc** thêm crate YAML qua license gate — ghi quyết định trong PR); kiểm `FRONTMATTER_*`, `ID_PATTERN`, `TEMPLATE_SECTION_MISSING`. Output `text|json|github` (annotation `::error file=…,line=…`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FND-002, TC-UNIT-FND-003 (fixtures từ T-F00-17)
- **DoD:**
  - [x] Fixtures good → 0 lỗi; bad → đúng mã lỗi + dòng
  - [x] Chạy trên `specs/` thật (F00–F03) không false-positive
- **Trạng thái:** Done

## T-F00-08 — speclint: ID tồn tại + link tương đối
- **Refs:** REQ-F00-06, AC-F00-05
- **Depends:** T-F00-07
- **Files (phạm vi được sửa):** `tools/speclint/src/ids.rs`, `tools/speclint/src/links.rs`, tests
- **Mô tả:** Xây chỉ mục ID từ `id_sources`; chấp nhận wildcard `TC-…-*`; ID đánh dấu `(đề xuất)` (ví dụ ADR chưa tạo) chỉ hợp lệ trong mục Câu hỏi mở/Rollout. Kiểm link `[..](rel)` + anchor `#…` (anchor: cảnh báo).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FND-004, TC-UNIT-FND-005
- **DoD:**
  - [x] `FR-999` → `ID_UNKNOWN`; link gãy → `LINK_BROKEN`
  - [x] Thời gian `check` toàn repo ≤ 10 s (TC-PERF-FND-003)
- **Trạng thái:** Done

## T-F00-09 — speclint: EARS, REQ↔AC↔TC, câu hỏi mở, tasks, `locked`
- **Refs:** REQ-F00-07, REQ-F00-08, REQ-F00-09, AC-F00-06, AC-F00-07
- **Depends:** T-F00-08
- **Files (phạm vi được sửa):** `tools/speclint/src/{ears.rs,coverage.rs,questions.rs,tasks.rs,locked.rs}`, tests
- **Mô tả:** EARS theo cột "Loại" (Event→WHEN, State→WHILE, Unwanted→IF…THEN, Optional→WHERE, Ubiquitous→SHALL); REQ_NO_AC; AC_NO_TC; câu hỏi mở theo status; tasks: field bắt buộc, `Depends` hợp lệ, không vòng, routing hợp lệ. `locked --base <ref>`: dùng `git` CLI (không thêm crate git2).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-FND-006, TC-UNIT-FND-007, TC-INT-FND-004 (repo git tạm trong `tempdir`)
- **DoD:**
  - [x] Mỗi mã lỗi có ≥ 1 test âm + 1 test dương
  - [x] 4 spec F00–F03 qua sạch (hoặc lỗi thật được báo lại cho spec-writer)
- **Trạng thái:** Done

## T-F00-10 — speclint `rtm` (warn/enforce) + sinh `04_RTM.generated.md`
- **Refs:** REQ-F00-10, REQ-F00-11, AC-F00-08
- **Depends:** T-F00-07
- **Files (phạm vi được sửa):** `tools/speclint/src/rtm.rs`, tests, `docs/03-requirements/04_RTM.generated.md` (sinh)
- **Mô tả:** Đọc bảng SRS (Ưu tiên, Release), `refs.fr` của spec, TC trong `verification.md` của spec Verified+, tag TC trong mã. `mode` từ rules. Sinh bảng FR | Tên | SPEC | TC (header `@generated`, không sửa tay).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FND-008, TC-UNIT-FND-009
- **DoD:**
  - [x] Ở repo hiện tại: liệt kê FR(M, MVP) chưa có spec dưới dạng cảnh báo, thoát 0
  - [x] `--mode enforce` trên fixture → thoát ≠ 0
- **Trạng thái:** Done

## T-F00-11 — `tools/i18n-check` (parity, placeholder, key format, tooltip fields, NFC)
- **Refs:** REQ-F00-12, AC-F00-09, FR-158, FR-162, NFR-056, NFR-057, NFR-059
- **Depends:** T-F00-03
- **Files (phạm vi được sửa):** `tools/i18n-check/**`, `package.json` (script `i18n:check`), `tools/i18n-check/i18n-check.config.json`
- **Mô tả:** Theo `contracts/i18n-check.config.json`. Flatten, parity, placeholder, regex key, trường tooltip (mức `warn` đến khi Q3 chốt), `@todo` trong vi → lỗi, NFC (NFR-059). Quét usage trong `ui/src`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-FND-010, TC-UNIT-FND-011 (Vitest, fixtures JSON nhỏ do T-F00-17 tạo)
- **DoD:**
  - [x] Locales hiện tại (766 key) → thoát 0
  - [x] ≤ 5 s cho fixture 5.000 key (TC-PERF-FND-003)
- **Trạng thái:** Done

## T-F00-12 — ESLint rule `no-literal-ui-strings`
- **Refs:** REQ-F00-13, AC-F00-10, FR-160
- **Depends:** T-F00-11
- **Files (phạm vi được sửa):** `ui/eslint-rules/no-literal-ui-strings.js`, `ui/eslint.config.js`, `ui/tests/eslint/no-literal-ui-strings.test.ts`
- **Mô tả:** Rule AST cho `.svelte` (qua `eslint-plugin-svelte`, cần license gate — devDependency) và `.ts` (JSX không dùng). Ngoại lệ theo plan §2.4.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-FND-012 (ESLint `RuleTester`, ≥ 10 case dương/âm — Haiku có thể sinh bảng case)
- **DoD:**
  - [x] `pnpm lint` xanh trên `ui/` hiện tại; case `<button>Lưu</button>` đỏ
- **Trạng thái:** Done

## T-F00-13 — speclint `models` + `models/models.lock.json` rỗng + `models/LICENSES/`
- **Refs:** REQ-F00-15, REQ-F00-16, AC-F00-12, NFR-045, RISK-004
- **Depends:** T-F00-07
- **Files (phạm vi được sửa):** `tools/speclint/src/models.rs`, tests, `models/models.lock.json` (`"models": []`), `models/models.lock.schema.json` (chép từ contracts), `models/LICENSES/.gitkeep`, `models/README.md`
- **Mô tả:** Validate JSON Schema (crate `jsonschema` — có trong BOM #16) + rule ngữ nghĩa (`MODEL_*`), `--profile release --emit resources-manifest.json` loại `dev_only`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FND-013, TC-UNIT-FND-014 (fixtures: thiếu dataset, RED, YELLOW+ship không duyệt, YELLOW dev_only, GREEN hợp lệ)
- **DoD:**
  - [x] `contracts/models.lock.example.json` (đổi sha giả) validate đúng
  - [x] Release profile không bao giờ xuất model `dev_only`
- **Trạng thái:** Done

## T-F00-14 — Workflow `spec-gate.yml` + `ci-lint` + CODEOWNERS + PR/Issue template
- **Refs:** REQ-F00-04, REQ-F00-18, REQ-F00-20, AC-F00-02, AC-F00-14
- **Depends:** T-F00-09, T-F00-10, T-F00-11, T-F00-13
- **Files (phạm vi được sửa):** `.github/workflows/spec-gate.yml`, `tools/speclint/src/cilint.rs`, `.github/CODEOWNERS`, `.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/{bug.yml,task.yml}`, `.github/dependabot.yml`
- **Mô tả:** Chép `contracts/ci/spec-gate.yml`; rule `CI_TOOLCHAIN_UNPINNED`; PR template: link task, DoD checklist, ảnh vi/en, "Đã chạy cargo deny?". CODEOWNERS theo 01_REPO_STRUCTURE §5 (+ `specs/constitution.md` → TL + PM).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust (template Markdown/YAML có thể giao Haiku trong cùng PR; `cilint.rs` do Sonnet)
- **Test trước:** TC-UNIT-FND-001, TC-INT-FND-007
- **DoD:**
  - [ ] PR từ nhánh `spike/x` bị chặn; title sai bị chặn
- **Trạng thái:** Written + YAML-validated; `ci-lint` tested locally; branch-policy/pr-title need GitHub

## T-F00-15 — `.claude/` agents, commands, hooks (guard spec Approved)
- **Refs:** REQ-F00-17, AC-F00-13, SDD §7.3
- **Depends:** T-F00-02
- **Files (phạm vi được sửa):** `.claude/agents/*.md` (6), `.claude/commands/{spec-new,spec-plan,spec-tasks,spec-analyze,task-run,spec-verify,change-new}.md`, `.claude/settings.json`, `tools/hooks/guard-approved-spec.sh`, `tools/hooks/guard-bash.sh`, `tools/hooks/tests/*.json`
- **Mô tả:** Theo `03_REPO_LAYOUT_FOR_SPECS.md` §4–6, đối chiếu frontmatter subagent/hook với tài liệu Claude Code hiện hành. Hook đọc JSON từ stdin, trả quyết định chặn + thông điệp tiếng Việt.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust; **review bắt buộc Opus** (quyền agent)
- **Test trước:** TC-INT-FND-006 (chạy hook với JSON mẫu: spec Approved → chặn; Draft → cho phép; `git push --force` → chặn)
- **DoD:**
  - [x] Test hook xanh; settings không cấp quyền rộng hơn cần thiết
- **Trạng thái:** Done

## T-F00-16 — `tools/dev-setup.sh --check` + thử trên WSL sạch
- **Refs:** REQ-F00-19, AC-F00-15, IMP-FND-004
- **Depends:** T-F00-02
- **Files (phạm vi được sửa):** `tools/dev-setup.sh`, `docs/07-engineering/02_DEV_ENV_WSL.md` (chỉ mục "Kiểm tra nhanh")
- **Mô tả:** Script idempotent, `--check` chỉ kiểm (rustup/toolchain ghim, cargo tools, node 22, pnpm 9, gói apt WebKitGTK 4.1, git-lfs, mold, vulkaninfo tùy chọn), in lệnh sửa. Không tự `sudo` khi `--check`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; chạy thử: human (2 dev)
- **Test trước:** `shellcheck` sạch; TC-E2E-FND-001 (biên bản 2 dev, thời gian)
- **DoD:**
  - [ ] 2 dev dựng được ≤ 60 phút, ghi vào verification
- **Trạng thái:** Script + shellcheck done; 2-dev WSL timing (TC-E2E-FND-001) pending (human)

## T-F00-17 — Fixtures test cho speclint & i18n-check
- **Refs:** AC-F00-04…AC-F00-09, AC-F00-12
- **Depends:** —
- **Files (phạm vi được sửa):** `tools/speclint/tests/fixtures/{good,bad}/**`, `tools/i18n-check/tests/fixtures/**`, `tools/speclint/tests/fixtures/models/*.json`
- **Mô tả:** Mỗi mã lỗi trong `speclint.rules.yaml` và `i18n-check.config.json` một fixture âm tối thiểu + một bộ dương (copy rút gọn từ template). Không viết mã sản phẩm.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** (chính là test data)
- **DoD:**
  - [x] Bảng "mã lỗi → fixture" trong `tools/speclint/tests/fixtures/README.md` phủ 100% mã lỗi
- **Trạng thái:** Done

## T-F00-18 — PR canary, bật required checks, đo thời gian CI, điền verification
- **Refs:** AC-F00-03, AC-F00-16, TC-PERF-FND-001
- **Depends:** T-F00-05, T-F00-06, T-F00-12, T-F00-14, T-F00-15, T-F00-16
- **Files (phạm vi được sửa):** `specs/features/SPEC-F00-monorepo-ci/verification.md`, `specs/features/SPEC-F00-monorepo-ci/tasks.md` (trạng thái)
- **Mô tả:** Mở PR canary (4 lỗi cố ý) → xác nhận đúng job đỏ rồi đóng; chạy 10 PR nhỏ đo thời gian; bật branch protection required checks `pr-ok`, `spec-gate-ok`; điền verification.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust (bật protection: human TL)
- **Test trước:** —
- **DoD:**
  - [ ] verification.md đủ số đo thật; required checks bật; trình S3 gate
- **Trạng thái:** Skipped (needs GitHub/Windows runners)
